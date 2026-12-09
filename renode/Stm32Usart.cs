// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// USART models for the STM32 targets of mspice-emu (emu#007), written from
// the reference manuals: STM32F4 (RM0090 section 30) and STM32G0 (RM0444
// section 33, FIFO off). Asynchronous mode, oversampling 16, 16 MHz
// kernel clock: bit time = BRR / 16 MHz.
//
// The line takes time: a byte written to TDR goes to the shift register
// when it is free; TXE is clear while TDR waits, TC is set when the last
// frame ends. At the start of each frame the byte goes to mspice-emu
// (`MspiceTransmit`). Received bytes come from mspice-emu
// (`MspiceReceive`) at the end of their stop bit. Renode's own STM32 UART
// models send without line time and delay received bytes by an extra frame.
//
// Not modelled: synchronous, LIN, IrDA, smartcard and half-duplex modes,
// hardware flow control, DMA, overrun and noise errors, OVER8, FIFO mode.

using System;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.UART
{
    public abstract class MspiceStm32UsartBase : IDoubleWordPeripheral, IKnownSize
    {
        protected MspiceStm32UsartBase(IMachine machine)
        {
            this.machine = (Machine)machine;
        }

        // Set by the endpoint: (bit time in ps, format like "8N1", byte) at
        // the start of a frame.
        public Action<long, string, byte> MspiceTransmit { get; set; }

        // Frame time in ps with the current settings (0: BRR not set).
        public long MspiceFramePs => BitPs * FrameBits;

        // The receiver is on (UE and RE): it sees a start bit now.
        public bool MspiceReceiverOn => Enabled && ReceiverEnabled;

        // A byte whose stop bit ends now. `false`: receiver off, dropped.
        public bool MspiceReceive(byte value)
        {
            if(!Enabled || !ReceiverEnabled)
            {
                return false;
            }
            rdr = value;
            rxne = true;
            UpdateInterrupt();
            return true;
        }

        [DefaultInterrupt]
        public GPIO IRQ { get; } = new GPIO();

        public long Size => 0x400;

        public abstract uint ReadDoubleWord(long offset);

        public abstract void WriteDoubleWord(long offset, uint value);

        public virtual void Reset()
        {
            generation++;
            cr1 = cr2 = cr3 = brr = 0;
            rdr = tdr = 0;
            rxne = false;
            tdrFull = false;
            shifting = false;
            tc = true;
            IRQ.Unset();
        }

        protected abstract bool Enabled { get; }

        protected abstract bool TransmitterEnabled { get; }

        protected abstract bool ReceiverEnabled { get; }

        // 7, 8 or 9 bits per frame including parity.
        protected abstract int WordBits { get; }

        protected bool ParityEnabled => (cr1 & (1u << 10)) != 0;

        protected bool OddParity => (cr1 & (1u << 9)) != 0;

        protected bool Txe => !tdrFull;

        protected long BitPs => (long)(brr & 0xFFFF) * (PsPerSecond / ClockHz);

        protected int StopBits => ((cr2 >> 12) & 3) == 2 ? 2 : 1;

        protected int FrameBits => 1 + WordBits + StopBits;

        protected string Format
        {
            get
            {
                var data = ParityEnabled ? WordBits - 1 : WordBits;
                var parity = ParityEnabled ? (OddParity ? 'O' : 'E') : 'N';
                return $"{data}{parity}{StopBits}";
            }
        }

        protected uint ReadData()
        {
            rxne = false;
            UpdateInterrupt();
            return rdr;
        }

        protected void WriteData(uint value)
        {
            if(!Enabled || !TransmitterEnabled)
            {
                this.Log(LogLevel.Warning, "byte 0x{0:X2} written while the transmitter is off, dropped", value & 0xFF);
                return;
            }
            tdr = value;
            tdrFull = true;
            if(!shifting)
            {
                StartFrame();
            }
            UpdateInterrupt();
        }

        protected void ControlChanged()
        {
            if(!Enabled)
            {
                // UE = 0 stops the transfer and resets the status.
                generation++;
                shifting = false;
                tdrFull = false;
                rxne = false;
                tc = true;
            }
            UpdateInterrupt();
        }

        // RXNEIE, TCIE, TXEIE in CR1 bits 5 to 7 on both chips.
        protected void UpdateInterrupt()
        {
            var irq = (rxne && (cr1 & (1u << 5)) != 0)
                || (tc && (cr1 & (1u << 6)) != 0)
                || (Txe && (cr1 & (1u << 7)) != 0);
            IRQ.Set(irq);
        }

        private void StartFrame()
        {
            var value = (byte)tdr;
            tdrFull = false;
            shifting = true;
            tc = false;
            var frame = MspiceFramePs;
            var gen = ++generation;
            UpdateInterrupt();
            MspiceTransmit?.Invoke(BitPs, Format, value);
            var delayNs = (ulong)Math.Max(1, (frame + 999) / 1000);
            machine.ScheduleAction(TimeInterval.FromNanoseconds(delayNs), _ => FrameDone(gen), "mspice-usart");
        }

        private void FrameDone(int gen)
        {
            if(gen != generation)
            {
                return;
            }
            shifting = false;
            if(tdrFull)
            {
                StartFrame();
                return;
            }
            tc = true;
            UpdateInterrupt();
        }

        protected const long PsPerSecond = 1000000000000L;
        protected const long ClockHz = 16000000L;

        protected uint cr1, cr2, cr3, brr;
        protected bool rxne;
        protected bool tc;

        private readonly Machine machine;
        private uint rdr, tdr;
        private bool tdrFull;
        private bool shifting;
        private int generation;
    }

    // STM32F4 USART (RM0090 30.6): SR 0x00, DR 0x04, BRR 0x08, CR1 0x0C,
    // CR2 0x10, CR3 0x14.
    public class MspiceStm32F4Usart : MspiceStm32UsartBase
    {
        public MspiceStm32F4Usart(IMachine machine) : base(machine)
        {
            Reset();
        }

        public override uint ReadDoubleWord(long offset)
        {
            switch(offset)
            {
            case 0x00:
                return (Txe ? 1u << 7 : 0) | (tc ? 1u << 6 : 0) | (rxne ? 1u << 5 : 0);
            case 0x04:
                return ReadData();
            case 0x08:
                return brr;
            case 0x0C:
                return cr1;
            case 0x10:
                return cr2;
            case 0x14:
                return cr3;
            default:
                return 0;
            }
        }

        public override void WriteDoubleWord(long offset, uint value)
        {
            switch(offset)
            {
            case 0x00:
                // TC and RXNE: write 0 clears.
                if((value & (1u << 6)) == 0)
                {
                    tc = false;
                }
                if((value & (1u << 5)) == 0)
                {
                    rxne = false;
                }
                UpdateInterrupt();
                break;
            case 0x04:
                WriteData(value & 0x1FF);
                break;
            case 0x08:
                brr = value & 0xFFFF;
                break;
            case 0x0C:
                cr1 = value & 0xBFFF;
                ControlChanged();
                break;
            case 0x10:
                cr2 = value & 0x7F7F;
                break;
            case 0x14:
                cr3 = value & 0xFFF;
                break;
            default:
                this.Log(LogLevel.Warning, "Unhandled write to offset 0x{0:X}.", offset);
                break;
            }
        }

        protected override bool Enabled => (cr1 & (1u << 13)) != 0;

        protected override bool TransmitterEnabled => (cr1 & (1u << 3)) != 0;

        protected override bool ReceiverEnabled => (cr1 & (1u << 2)) != 0;

        protected override int WordBits => (cr1 & (1u << 12)) != 0 ? 9 : 8;
    }

    // STM32G0 USART (RM0444 33.8): CR1 0x00, CR2 0x04, CR3 0x08, BRR 0x0C,
    // ISR 0x1C, ICR 0x20, RDR 0x24, TDR 0x28.
    public class MspiceStm32G0Usart : MspiceStm32UsartBase
    {
        public MspiceStm32G0Usart(IMachine machine) : base(machine)
        {
            Reset();
        }

        public override uint ReadDoubleWord(long offset)
        {
            switch(offset)
            {
            case 0x00:
                return cr1;
            case 0x04:
                return cr2;
            case 0x08:
                return cr3;
            case 0x0C:
                return brr;
            case 0x1C:
            {
                var isr = (Txe ? 1u << 7 : 0) | (tc ? 1u << 6 : 0) | (rxne ? 1u << 5 : 0);
                if(Enabled && TransmitterEnabled)
                {
                    isr |= 1u << 21; // TEACK
                }
                if(Enabled && ReceiverEnabled)
                {
                    isr |= 1u << 22; // REACK
                }
                return isr;
            }
            case 0x24:
                return ReadData();
            default:
                return 0;
            }
        }

        public override void WriteDoubleWord(long offset, uint value)
        {
            switch(offset)
            {
            case 0x00:
                cr1 = value;
                ControlChanged();
                break;
            case 0x04:
                cr2 = value;
                break;
            case 0x08:
                cr3 = value;
                break;
            case 0x0C:
                brr = value & 0xFFFF;
                break;
            case 0x18:
                // RQR: RXFRQ (bit 3) drops the received byte.
                if((value & (1u << 3)) != 0)
                {
                    rxne = false;
                    UpdateInterrupt();
                }
                break;
            case 0x20:
                // ICR: TCCF (bit 6).
                if((value & (1u << 6)) != 0)
                {
                    tc = false;
                    UpdateInterrupt();
                }
                break;
            case 0x28:
                WriteData(value & 0x1FF);
                break;
            default:
                this.Log(LogLevel.Warning, "Unhandled write to offset 0x{0:X}.", offset);
                break;
            }
        }

        protected override bool Enabled => (cr1 & (1u << 0)) != 0;

        protected override bool TransmitterEnabled => (cr1 & (1u << 3)) != 0;

        protected override bool ReceiverEnabled => (cr1 & (1u << 2)) != 0;

        // M1 (bit 28), M0 (bit 12): 00 8 bit, 01 9 bit, 10 7 bit.
        protected override int WordBits
        {
            get
            {
                var m = ((cr1 >> 12) & 1) | (((cr1 >> 28) & 1) << 1);
                return m == 1 ? 9 : m == 2 ? 7 : 8;
            }
        }
    }
}
