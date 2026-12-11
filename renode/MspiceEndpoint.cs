// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// mspice-emu endpoint inside Renode (emu#007). Loaded with `include`, started
// with the monitor command `machine MspiceServe <port> <chip>`. Connects to
// mspice-emu on 127.0.0.1:<port> and speaks the line protocol of the other
// emulator bridges (see bridge/src/line_child.rs), times in ps:
//
//   to mspice-emu:   ready | edge <ps> <pin> <0|1> | uart <ps> <usart> <bit_ps>
//                    <fmt> <byte> | sample <ps> <pin> | power <ps> cpu <state>
//                    <hz, 0: none> [<detail>] | stopped <ps> <event|horizon> |
//                    log <code> <text> | error <code> <text>
//   from mspice-emu: run <ps> | pin <ps> <pin> <0|1> | uart <ps> <usart>
//                    <byte> | adc <channel>... | value <code> | discard <ps> |
//                    quit
//
// Every output stops the run: the emulation thread waits in WaitForRun()
// for the next `run`, so no instruction runs between an output and the
// answer, and two runs give the same lines.

using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net.Sockets;
using System.Text.RegularExpressions;
using System.Threading;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Logging.Backends;
using Antmicro.Renode.Peripherals;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Peripherals.CPU;
using Antmicro.Renode.Peripherals.GPIOPort;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.Miscellaneous
{
    public static class MspiceEndpoint
    {
        public static void MspiceServe(this Machine machine, int port, string chip)
        {
            var endpoint = new Endpoint(machine, chip);
            endpoint.Serve(port);
        }
    }

    internal sealed class Endpoint
    {
        public Endpoint(Machine machine, string chip)
        {
            this.machine = machine;
            this.chip = chip;
        }

        public void Serve(int port)
        {
            var client = new TcpClient();
            client.Connect("127.0.0.1", port);
            client.NoDelay = true;
            var stream = client.GetStream();
            input = new StreamReader(stream);
            output = new StreamWriter(stream) { NewLine = "\n" };
            HookPins();
            HookUarts();
            HookAdcs();
            HookPower();
            // Synchronous logging: a warning reaches UnmodelledWrites in the
            // thread that wrote the register, before the next output.
            var logger = EmulationManager.Instance.CurrentEmulation.CurrentLogger;
            logger.GetType().GetProperty("SynchronousLogging")?.SetValue(logger, true);
            Logger.AddBackend(new UnmodelledWrites(this), "mspice", true);
            Say("ready");
            WaitForRun();
            EmulationManager.Instance.CurrentEmulation.StartAll();
            quit.WaitOne();
            Environment.Exit(exitCode);
        }

        // ---------------------------------------------------------- time

        private ulong Now()
        {
            if(machine.SystemBus.TryGetCurrentCPU(out var cpu))
            {
                cpu.SyncTime();
            }
            return machine.ElapsedVirtualTime.TimeElapsed.TotalNanoseconds * 1000;
        }

        // Runs `action` at `at` ps (rounded up to Renode's ns). An action
        // scheduled from inside an MMIO access can come a few cycles early
        // (the CPU time seen there lags): then it waits again, so it never
        // runs before `at`.
        private void At(ulong at, Action action)
        {
            var now = Now();
            var delay = at > now ? (at - now + 999) / 1000 : 0;
            machine.ScheduleAction(TimeInterval.FromNanoseconds(delay), _ =>
            {
                if(!quitting && Now() < at)
                {
                    At(at, action);
                    return;
                }
                action();
            }, "mspice");
        }

        // ------------------------------------------------------ protocol

        // Also called from Renode's logger (UnmodelledWrites).
        internal void Say(string line)
        {
            lock(output)
            {
                output.WriteLine(line);
                output.Flush();
            }
        }

        private void Fail(string code, string text)
        {
            if(!quitting)
            {
                Say($"error {code} {text}");
            }
            Quit(1);
        }

        private void Quit(int code)
        {
            // Exit from the monitor thread: this (emulation) thread must not
            // block Renode's shutdown.
            exitCode = code;
            quitting = true;
            quit.Set();
        }

        // An output at `time`: the run stops there.
        private void StopEvent(ulong time)
        {
            stoppedPs = time;
            horizonGeneration++;
            Say($"stopped {time} event");
            WaitForRun();
        }

        private void WaitForRun()
        {
            while(!quitting)
            {
                var line = input.ReadLine();
                if(line == null || line == "quit")
                {
                    Quit(0);
                    return;
                }
                var parts = line.Split(' ');
                switch(parts[0])
                {
                case "run":
                    StartRun(ulong.Parse(parts[1]));
                    return;
                case "pin":
                    QueuePin(ulong.Parse(parts[1]), parts[2], parts[3] == "1");
                    break;
                case "uart":
                    QueueUart(ulong.Parse(parts[1]), int.Parse(parts[2]), byte.Parse(parts[3]));
                    break;
                case "adc":
                    adcChannels = new HashSet<int>(parts.Skip(1).Select(int.Parse));
                    break;
                case "discard":
                    Discard(ulong.Parse(parts[1]));
                    break;
                default:
                    Fail("EMU015", $"unknown command '{line}'");
                    return;
                }
            }
        }

        private void StartRun(ulong horizon)
        {
            var generation = ++horizonGeneration;
            At(horizon, () =>
            {
                if(quitting || generation != horizonGeneration)
                {
                    return;
                }
                stoppedPs = Now();
                Say($"stopped {stoppedPs} horizon");
                WaitForRun();
            });
        }

        // ---------------------------------------------------------- pins

        private void HookPins()
        {
            foreach(var gpio in machine.GetPeripheralsOfType<STM32_GPIOPort>())
            {
                if(!machine.TryGetAnyName(gpio, out var name) || !name.StartsWith("sysbus.gpioPort"))
                {
                    continue;
                }
                var letter = name.Substring("sysbus.gpioPort".Length);
                for(var pin = 0; pin < 16; pin++)
                {
                    var label = $"P{letter}{pin}";
                    ports[label] = (gpio, pin);
                    if(gpio.Connections.TryGetValue(pin, out var line) && line is IGPIOWithHooks hooks)
                    {
                        var port = gpio;
                        var number = pin;
                        hooks.AddStateChangedHook(level => PinChanged(port, number, label, level));
                    }
                }
            }
        }

        private void PinChanged(STM32_GPIOPort port, int pin, string label, bool level)
        {
            if(quitting || driving)
            {
                return;
            }
            // MODER: 00 input, 01 output, 10 alternate function, 11 analog.
            var mode = (port.ReadDoubleWord(0) >> (2 * pin)) & 3;
            if(mode != 1 && mode != 2)
            {
                return;
            }
            var now = Now();
            Say($"edge {now} {label} {(level ? 1 : 0)}");
            StopEvent(now);
        }

        private void QueuePin(ulong time, string label, bool level)
        {
            if(!ports.TryGetValue(label, out var target))
            {
                Fail("EMU015", $"unknown pin '{label}'");
                return;
            }
            var id = ++inputId;
            pending[id] = time;
            At(time, () =>
            {
                if(quitting || !pending.Remove(id))
                {
                    return;
                }
                driving = true;
                target.port.OnGPIO(target.pin, level);
                driving = false;
            });
        }

        private void Discard(ulong after)
        {
            foreach(var id in pending.Where(entry => entry.Value > after).Select(entry => entry.Key).ToList())
            {
                pending.Remove(id);
            }
        }

        // ---------------------------------------------------------- UART

        // USART1 and USART2 are own models (Stm32Usart.cs); they are found
        // by name and used through reflection (BCL delegate types only).
        private void HookUarts()
        {
            foreach(var number in new[] { 1, 2 })
            {
                if(!machine.TryGetByName<IPeripheral>($"sysbus.uart{number}", out var usart))
                {
                    continue;
                }
                var type = usart.GetType();
                var transmit = type.GetProperty("MspiceTransmit");
                var receive = type.GetMethod("MspiceReceive");
                var frame = type.GetProperty("MspiceFramePs");
                var on = type.GetProperty("MspiceReceiverOn");
                if(transmit == null || receive == null || frame == null || on == null)
                {
                    continue;
                }
                var usartNumber = number;
                transmit.SetValue(usart, (Action<long, string, byte>)((bitPs, format, value) => Transmitted(usartNumber, bitPs, format, value)));
                uarts[number] = (value => (bool)receive.Invoke(usart, new object[] { value }), () => (long)frame.GetValue(usart), () => (bool)on.GetValue(usart));
            }
        }

        // The model starts a frame now: report the byte, stop the run.
        private void Transmitted(int number, long bitPs, string format, byte value)
        {
            if(quitting)
            {
                return;
            }
            var now = Now();
            Say($"uart {now} {number} {bitPs} {format} {value}");
            StopEvent(now);
        }

        // RX byte with its start bit at `time`: the receiver has it after the
        // stop bit (frame time with the settings at the start bit). Receiver
        // off (UE or RE clear) at the start bit or at the stop bit: dropped
        // with EMU022 (a receiver switched on mid-frame misses the start
        // bit).
        private void QueueUart(ulong time, int number, byte value)
        {
            if(!uarts.TryGetValue(number, out var uart))
            {
                Fail("EMU015", $"no USART{number}");
                return;
            }
            var id = ++inputId;
            pending[id] = time;
            At(time, () =>
            {
                if(quitting || !pending.ContainsKey(id))
                {
                    return;
                }
                if(!uart.receiverOn())
                {
                    pending.Remove(id);
                    Say($"log EMU022 UART RX byte 0x{value:x2} dropped, receiver disabled");
                    return;
                }
                // `pending` keeps the start time for `discard`.
                At(time + (ulong)uart.framePs(), () =>
                {
                    if(quitting || !pending.Remove(id))
                    {
                        return;
                    }
                    if(!uart.receive(value))
                    {
                        Say($"log EMU022 UART RX byte 0x{value:x2} dropped, receiver disabled");
                    }
                });
            });
        }

        // --------------------------------------------------- power (emu#028)

        // WFI enters `sleep`, or with SCR.SLEEPDEEP the low-power mode of
        // the PWR control register; leaving WFI is `run` with the core clock
        // (HCLK) from the RCC registers. PWR is not modelled by Renode and
        // the CPU keeps its 16 MIPS: the registers are taken from the writes
        // of the firmware (bus watchpoints), and the timing does not change.
        //
        // Renode calls the WFI hook at the start of the next time quantum
        // (100 us), not at the WFI: the time of the WFI comes from the
        // instructions executed since the last wake-up (16 MIPS, one
        // instruction = 62500 ps).
        private void HookPower()
        {
            foreach(var cpu in machine.GetPeripheralsOfType<ICPUWithHooks>())
            {
                cpu.AddHookAtWfiStateChange(WfiChanged);
                powerCpu = cpu;
            }
            var f4 = chip == "stm32f4";
            var rcc = f4 ? 0x40023800UL : 0x40021000UL;
            // Reset values (RM0090 7.3, RM0444 5.4).
            rccCr = f4 ? 0x83u : 0x500u;
            rccPll = f4 ? 0x24003010u : 0x1000u;
            Watch(0xE000ED10UL, value => scr = value);
            Watch(0x40007000UL, value => pwrCr = value);
            Watch(rcc + 0x00UL, value => { rccCr = value; ClockWritten(); });
            Watch(rcc + (f4 ? 0x04UL : 0x0CUL), value => { rccPll = value; ClockWritten(); });
            Watch(rcc + 0x08UL, value => { rccCfgr = value; ClockWritten(); });
            clockHz = CoreClock();
        }

        private void Watch(ulong address, Action<uint> written)
        {
            machine.SystemBus.AddWatchpointHook(address, SysbusAccessWidth.DoubleWord, Access.Write,
                (cpu, at, width, value) => written((uint)value));
        }

        private void WfiChanged(bool inWfi)
        {
            if(quitting || inWfi == asleep)
            {
                return;
            }
            asleep = inWfi;
            var now = Now();
            var instructions = powerCpu.ExecutedInstructions;
            if(inWfi)
            {
                var at = awakePs + (instructions - awakeInstructions) * PsPerInstruction;
                // Never before the end of the last run (an event of a
                // peripheral in the same quantum after the WFI came first).
                at = Math.Max(Math.Min(at, now), stoppedPs);
                Say($"power {at} cpu {SleepState()}");
                StopEvent(at);
                return;
            }
            awakePs = now;
            awakeInstructions = instructions;
            clockHz = CoreClock();
            Say($"power {now} cpu run {clockHz}");
            StopEvent(now);
        }

        // A clock register changed: a new core clock is reported while the
        // CPU runs (it cannot change in WFI).
        private void ClockWritten()
        {
            var hz = CoreClock();
            if(quitting || asleep || hz == clockHz)
            {
                return;
            }
            clockHz = hz;
            var now = Now();
            Say($"power {now} cpu run {hz}");
            StopEvent(now);
        }

        // State, clock 0 (none) and detail of a WFI. SCR.SLEEPDEEP (bit 2);
        // F4 PWR_CR.PDDS (bit 1, RM0090 5.4.1); G0 PWR_CR1.LPMS (bits 2:0,
        // RM0444 4.4.1, 010 reserved: taken as Stop 1).
        private string SleepState()
        {
            if((scr & 4) == 0)
            {
                return "sleep 0";
            }
            if(chip == "stm32f4")
            {
                return (pwrCr & 2) != 0 ? "standby 0" : "stop 0";
            }
            switch(pwrCr & 7)
            {
            case 0:
                return "stop 0 stop0";
            case 1:
            case 2:
                return "stop 0 stop1";
            case 3:
                return "standby 0";
            default:
                return "shutdown 0";
            }
        }

        // HCLK in Hz from the clock registers; 0 when it depends on HSE,
        // whose frequency only the board knows.
        private ulong CoreClock()
        {
            const ulong Hsi = 16000000;
            ulong sysclk;
            uint hpre;
            if(chip == "stm32f4")
            {
                // RM0090 7.3.2, 7.3.3: SW bits 1:0, HPRE bits 7:4, PLL
                // f = src * N / (M * P), PLLSRC bit 22.
                hpre = (rccCfgr >> 4) & 0xF;
                switch(rccCfgr & 3)
                {
                case 0:
                    sysclk = Hsi;
                    break;
                case 2:
                    var m = rccPll & 0x3F;
                    var n = (rccPll >> 6) & 0x1FF;
                    var p = (((rccPll >> 16) & 3) + 1) * 2;
                    sysclk = (rccPll & (1u << 22)) != 0 || m == 0 ? 0 : Hsi * n / (m * p);
                    break;
                default:
                    sysclk = 0;
                    break;
                }
            }
            else
            {
                // RM0444 5.4.1, 5.4.3, 5.4.4: SW bits 2:0, HPRE bits 11:8,
                // HSIDIV bits 13:11 of RCC_CR, PLLR f = src * N / (M * R).
                hpre = (rccCfgr >> 8) & 0xF;
                switch(rccCfgr & 7)
                {
                case 0:
                    sysclk = Hsi >> (int)((rccCr >> 11) & 7);
                    break;
                case 2:
                    var m = ((rccPll >> 4) & 7) + 1;
                    var n = (rccPll >> 8) & 0x7F;
                    var r = ((rccPll >> 29) & 7) + 1;
                    sysclk = (rccPll & 3) == 2 ? Hsi * n / (m * r) : 0;
                    break;
                case 3:
                    sysclk = 32000;
                    break;
                case 4:
                    sysclk = 32768;
                    break;
                default:
                    sysclk = 0;
                    break;
                }
            }
            // HPRE 0xxx: /1, 1000 to 1111: /2, /4, /8, /16, /64, /128, /256, /512.
            var divisors = new ulong[] { 2, 4, 8, 16, 64, 128, 256, 512 };
            return (hpre & 8) == 0 ? sysclk : sysclk / divisors[hpre & 7];
        }

        // ----------------------------------------------------------- ADC

        // The ADC models ask through `SampleProvider` (a BCL delegate: the
        // models are compiled into another assembly).
        private void HookAdcs()
        {
            foreach(var peripheral in machine.GetPeripheralsOfType<IPeripheral>())
            {
                var property = peripheral.GetType().GetProperty("SampleProvider");
                if(property != null && property.PropertyType == typeof(Func<int, uint>))
                {
                    property.SetValue(peripheral, (Func<int, uint>)Sample);
                }
            }
        }

        // Called by an ADC model at the sampling instant of `channel`;
        // returns the 12-bit result for 3.3 V reference.
        private uint Sample(int channel)
        {
            if(quitting)
            {
                return 0;
            }
            if(!adcChannels.Contains(channel) || !AdcPins.TryGetValue(chip, out var pins) || channel >= pins.Length)
            {
                Fail("EMU012", $"ADC channel {channel} has no mapped node");
                return 0;
            }
            var now = Now();
            Say($"sample {now} {pins[channel]}");
            while(!quitting)
            {
                var line = input.ReadLine();
                if(line == null || line == "quit")
                {
                    Quit(0);
                    return 0;
                }
                var parts = line.Split(' ');
                if(parts[0] == "value")
                {
                    // mspice-emu sends the 12-bit code: floor(V * 4096 / 3.3),
                    // saturated to 0 and 4095 (bridge/src/renode.rs).
                    return (uint)Math.Min(4095, long.Parse(parts[1]));
                }
                if(parts[0] == "quit")
                {
                    Quit(0);
                    return 0;
                }
                Fail("EMU015", $"expected 'value', got '{line}'");
            }
            return 0;
        }

        // ADC channel -> pin (F4: RM0090 table 7 of the datasheet, ADC1;
        // G0: RM0444 / datasheet pinout, ADC IN0 to IN11).
        private static readonly Dictionary<string, string[]> AdcPins = new Dictionary<string, string[]>
        {
            { "stm32f4", new[] { "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PC0", "PC1", "PC2", "PC3", "PC4", "PC5" } },
            { "stm32g0", new[] { "PA0", "PA1", "PA2", "PA3", "PA4", "PA5", "PA6", "PA7", "PB0", "PB1", "PB2", "PB10" } },
        };

        internal bool Quitting => quitting;

        private readonly Machine machine;
        private readonly string chip;
        private readonly Dictionary<string, (STM32_GPIOPort port, int pin)> ports = new Dictionary<string, (STM32_GPIOPort, int)>();
        private readonly Dictionary<int, (Func<byte, bool> receive, Func<long> framePs, Func<bool> receiverOn)> uarts = new Dictionary<int, (Func<byte, bool>, Func<long>, Func<bool>)>();
        private readonly Dictionary<long, ulong> pending = new Dictionary<long, ulong>();
        private readonly ManualResetEvent quit = new ManualResetEvent(false);
        private HashSet<int> adcChannels = new HashSet<int>();
        private StreamReader input;
        private StreamWriter output;
        private int horizonGeneration;
        private long inputId;
        private bool driving;
        private volatile bool quitting;
        private int exitCode;
        private const ulong PsPerInstruction = 62500;
        private ICPUWithHooks powerCpu;
        private ulong awakePs;
        private ulong awakeInstructions;
        private ulong stoppedPs;
        private bool asleep;
        private ulong clockHz;
        private uint scr;
        private uint pwrCr;
        private uint rccCr;
        private uint rccPll;
        private uint rccCfgr;
    }

    // Writes to registers that no model handles (Renode's "Unhandled write
    // to offset" warnings, also from the own models): one `log EMU017` line
    // per register, the run goes on (rd.md edge case).
    internal sealed class UnmodelledWrites : LoggerBackend
    {
        public UnmodelledWrites(Endpoint endpoint)
        {
            this.endpoint = endpoint;
        }

        public override void Log(LogEntry entry, Logger.TimestampType timestampType)
        {
            if(entry.Type != LogLevel.Warning || endpoint.Quitting)
            {
                return;
            }
            var match = Pattern.Match(entry.Message);
            if(!match.Success)
            {
                return;
            }
            var register = $"{entry.ObjectName}+{match.Groups[1].Value}";
            lock(seen)
            {
                if(!seen.Add(register))
                {
                    return;
                }
            }
            endpoint.Say($"log EMU017 write to unmodelled register {register} ignored");
        }

        private static readonly Regex Pattern = new Regex(@"^Unhandled write to offset (0x[0-9A-Fa-f]+)");

        private readonly Endpoint endpoint;
        private readonly HashSet<string> seen = new HashSet<string>();
    }
}
