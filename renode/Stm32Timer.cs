// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// General purpose timer (TIM2 to TIM5 style, up-counting) for the STM32
// targets of mspice-emu (emu#007), written from the reference manuals
// (RM0090 section 18, RM0444 section 22). Renode's STM32_Timer counts ARR
// ticks per period; the hardware counts ARR + 1 (0 to ARR), so timer outputs
// drifted by one tick per period.
//
// Time is exact: the counter is computed from the virtual time, each next
// event (update or compare) is scheduled at its time. Channel outputs
// (OCxREF xor CCxP while CCxE) go to `Connections[0..3]`, wired to the GPIO
// alternate functions in the platform files.
//
// Modelled: CR1 (CEN, OPM, ARPE), DIER (UIE, CCxIE), SR, EGR (UG, CCxG),
// CCMR1/2 output modes 0 to 7 and OCxPE, CCER (CCxE, CCxP), CNT, PSC
// (preloaded), ARR, CCR1 to CCR4. Not modelled: down and center counting,
// slave modes, input capture, DMA.

using System.Collections.Generic;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.Timers
{
    public class MspiceStm32Timer : IDoubleWordPeripheral, IKnownSize, INumberedGPIOOutput
    {
        public MspiceStm32Timer(IMachine machine, ulong frequency)
        {
            this.machine = (Machine)machine;
            this.frequency = frequency;
            var outputs = new Dictionary<int, IGPIO>();
            for(var i = 0; i < Channels; i++)
            {
                outputs[i] = new GPIO();
            }
            Connections = outputs;
            Reset();
        }

        public void Reset()
        {
            generation++;
            cr1 = 0;
            dier = 0;
            sr = 0;
            psc = 0;
            pscActive = 0;
            arr = 0xFFFFFFFF;
            arrActive = arr;
            ccmr[0] = ccmr[1] = 0;
            ccer = 0;
            for(var i = 0; i < Channels; i++)
            {
                ccr[i] = 0;
                ccrActive[i] = 0;
                reference[i] = false;
            }
            stoppedCount = 0;
            periodStart = 0;
            UpdateOutputs();
            IRQ.Unset();
        }

        public uint ReadDoubleWord(long offset)
        {
            switch((Register)offset)
            {
            case Register.Control1:
                return cr1;
            case Register.InterruptEnable:
                return dier;
            case Register.Status:
                CatchUp();
                return sr;
            case Register.CaptureCompareMode1:
                return ccmr[0];
            case Register.CaptureCompareMode2:
                return ccmr[1];
            case Register.CaptureCompareEnable:
                return ccer;
            case Register.Counter:
                return (uint)Count(Now());
            case Register.Prescaler:
                return psc;
            case Register.AutoReload:
                return arr;
            case Register.CaptureCompare1:
            case Register.CaptureCompare2:
            case Register.CaptureCompare3:
            case Register.CaptureCompare4:
                return ccr[(offset - (long)Register.CaptureCompare1) / 4];
            default:
                return 0;
            }
        }

        public void WriteDoubleWord(long offset, uint value)
        {
            var now = Now();
            CatchUp();
            switch((Register)offset)
            {
            case Register.Control1:
            {
                var wasRunning = Running;
                // Rebase before the change: the counter keeps its value.
                var count = Count(now);
                cr1 = value & 0x3FF;
                if(Running && !wasRunning)
                {
                    SetCount(now, count, alignToTick: false);
                }
                else if(!Running && wasRunning)
                {
                    stoppedCount = count;
                }
                break;
            }
            case Register.InterruptEnable:
                dier = value & 0x1F;
                break;
            case Register.Status:
                sr &= value | ~0x1Fu;
                break;
            case Register.EventGeneration:
                if((value & 1) != 0)
                {
                    // UG: counter and prescaler restart now, preloads apply.
                    ApplyPreloads();
                    SetCount(now, 0, alignToTick: false);
                    sr |= 1;
                }
                for(var i = 0; i < Channels; i++)
                {
                    if((value & (2u << i)) != 0)
                    {
                        sr |= 2u << i;
                    }
                }
                break;
            case Register.CaptureCompareMode1:
                ccmr[0] = value & 0xFFFF;
                ApplyForcedModes();
                break;
            case Register.CaptureCompareMode2:
                ccmr[1] = value & 0xFFFF;
                ApplyForcedModes();
                break;
            case Register.CaptureCompareEnable:
                ccer = value & 0xFFFF;
                break;
            case Register.Counter:
                SetCount(now, value, alignToTick: true);
                break;
            case Register.Prescaler:
                psc = value & 0xFFFF;
                break;
            case Register.AutoReload:
                arr = value;
                if((cr1 & Arpe) == 0)
                {
                    var count = Count(now);
                    arrActive = arr;
                    SetCount(now, count, alignToTick: true);
                }
                break;
            case Register.CaptureCompare1:
            case Register.CaptureCompare2:
            case Register.CaptureCompare3:
            case Register.CaptureCompare4:
            {
                var i = (int)((offset - (long)Register.CaptureCompare1) / 4);
                ccr[i] = value;
                if(!Preload(i))
                {
                    ccrActive[i] = value;
                }
                break;
            }
            default:
                this.Log(LogLevel.Warning, "Unhandled write to offset 0x{0:X}.", offset);
                return;
            }
            Refresh(now);
            UpdateOutputs();
            UpdateInterrupt();
            Schedule(now);
        }

        [DefaultInterrupt]
        public GPIO IRQ { get; } = new GPIO();

        public IReadOnlyDictionary<int, IGPIO> Connections { get; }

        public long Size => 0x400;

        private bool Running => (cr1 & 1) != 0;

        private long TickPs => (long)((pscActive + 1UL) * (PsPerSecond / frequency));

        private long PeriodTicks => (long)arrActive + 1;

        private bool Preload(int i) => (ccmr[i / 2] & (8u << (8 * (i % 2)))) != 0;

        private uint Mode(int i) => (ccmr[i / 2] >> (4 + 8 * (i % 2))) & 7;

        private long Now()
        {
            if(machine.SystemBus.TryGetCurrentCPU(out var cpu))
            {
                cpu.SyncTime();
            }
            return (long)machine.ElapsedVirtualTime.TimeElapsed.TotalNanoseconds * 1000;
        }

        // Counter value at `now`; `periodStart` is kept up to date by CatchUp.
        private ulong Count(long now)
        {
            if(!Running)
            {
                return stoppedCount;
            }
            var ticks = (now - periodStart) / TickPs;
            return (ulong)(ticks % PeriodTicks);
        }

        // Counter = `count` at `now`. `alignToTick`: keep the phase of the
        // running prescaler (write to CNT or ARR), else restart it (UG, CEN).
        private void SetCount(long now, ulong count, bool alignToTick)
        {
            if(!Running)
            {
                stoppedCount = count;
                return;
            }
            var tickStart = now;
            if(alignToTick)
            {
                tickStart = now - (now - periodStart) % TickPs;
            }
            periodStart = tickStart - (long)count * TickPs;
        }

        // Moves `periodStart` past every whole period up to now (update
        // events that happened without a scheduled action: none in normal
        // runs, every event is scheduled).
        private void CatchUp()
        {
            var now = Now();
            while(Running && now >= periodStart + PeriodTicks * TickPs)
            {
                UpdateEvent(periodStart + PeriodTicks * TickPs);
            }
        }

        private void UpdateEvent(long at)
        {
            periodStart = at;
            sr |= 1;
            ApplyPreloads();
            if((cr1 & Opm) != 0)
            {
                cr1 &= ~1u;
                stoppedCount = 0;
            }
        }

        private void ApplyPreloads()
        {
            pscActive = psc;
            arrActive = arr;
            for(var i = 0; i < Channels; i++)
            {
                ccrActive[i] = ccr[i];
            }
        }

        private void ApplyForcedModes()
        {
            for(var i = 0; i < Channels; i++)
            {
                switch(Mode(i))
                {
                case 4:
                    reference[i] = false;
                    break;
                case 5:
                    reference[i] = true;
                    break;
                }
            }
        }

        // OCxREF of the PWM modes from the counter value.
        private void Refresh(long now)
        {
            var count = Count(now);
            for(var i = 0; i < Channels; i++)
            {
                switch(Mode(i))
                {
                case 6:
                    reference[i] = count < ccrActive[i];
                    break;
                case 7:
                    reference[i] = count >= ccrActive[i];
                    break;
                }
            }
        }

        private void UpdateOutputs()
        {
            for(var i = 0; i < Channels; i++)
            {
                var enabled = (ccer & (1u << (4 * i))) != 0;
                var inverted = (ccer & (2u << (4 * i))) != 0;
                var level = enabled && (reference[i] ^ inverted);
                Connections[i].Set(level);
            }
        }

        private void UpdateInterrupt()
        {
            IRQ.Set((sr & dier & 0x1F) != 0);
        }

        // Next time at which the counter reaches a compare value or wraps.
        private void Schedule(long now)
        {
            var gen = ++generation;
            if(!Running)
            {
                return;
            }
            var count = Count(now);
            var start = periodStart + (now - periodStart) / (PeriodTicks * TickPs) * PeriodTicks * TickPs;
            var next = start + PeriodTicks * TickPs;
            for(var i = 0; i < Channels; i++)
            {
                if(ccrActive[i] > arrActive)
                {
                    continue;
                }
                var match = start + ccrActive[i] * TickPs;
                if(ccrActive[i] > count || (ccrActive[i] == count && match > now))
                {
                    if(match < next)
                    {
                        next = match;
                    }
                }
            }
            var delayNs = (ulong)((next - now + 999) / 1000);
            machine.ScheduleAction(TimeInterval.FromNanoseconds(delayNs), _ => Fire(gen, next), "mspice-timer");
        }

        private void Fire(int gen, long at)
        {
            if(gen != generation)
            {
                return;
            }
            if(at >= periodStart + PeriodTicks * TickPs)
            {
                UpdateEvent(periodStart + PeriodTicks * TickPs);
            }
            var count = (at - periodStart) / TickPs;
            for(var i = 0; i < Channels; i++)
            {
                if(ccrActive[i] != count || ccrActive[i] > arrActive)
                {
                    continue;
                }
                sr |= 2u << i;
                switch(Mode(i))
                {
                case 1:
                    reference[i] = true;
                    break;
                case 2:
                    reference[i] = false;
                    break;
                case 3:
                    reference[i] = !reference[i];
                    break;
                }
            }
            Refresh(at);
            UpdateOutputs();
            UpdateInterrupt();
            Schedule(at);
        }

        private const int Channels = 4;
        private const ulong PsPerSecond = 1000000000000UL;
        private const uint Opm = 1u << 3;
        private const uint Arpe = 1u << 7;

        private readonly Machine machine;
        private readonly ulong frequency;
        private readonly uint[] ccmr = new uint[2];
        private readonly uint[] ccr = new uint[Channels];
        private readonly uint[] ccrActive = new uint[Channels];
        private readonly bool[] reference = new bool[Channels];
        private int generation;
        private uint cr1;
        private uint dier;
        private uint sr;
        private uint psc;
        private uint pscActive;
        private uint arr;
        private uint arrActive;
        private uint ccer;
        private ulong stoppedCount;
        // Virtual time in ps at which the counter was 0 in the current period.
        private long periodStart;

        private enum Register : long
        {
            Control1 = 0x00,
            InterruptEnable = 0x0C,
            Status = 0x10,
            EventGeneration = 0x14,
            CaptureCompareMode1 = 0x18,
            CaptureCompareMode2 = 0x1C,
            CaptureCompareEnable = 0x20,
            Counter = 0x24,
            Prescaler = 0x28,
            AutoReload = 0x2C,
            CaptureCompare1 = 0x34,
            CaptureCompare2 = 0x38,
            CaptureCompare3 = 0x3C,
            CaptureCompare4 = 0x40,
        }
    }
}
