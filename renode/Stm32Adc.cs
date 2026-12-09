// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// ADC models for the STM32 targets of mspice-emu (emu#007), written from
// the reference manuals: STM32F4 ADC1 (RM0090 section 13) and STM32G0 ADC
// (RM0444 section 15). 12 bit, regular conversions of one channel, single
// or continuous, software start.
//
// The input is sampled at the start of a conversion through
// `SampleProvider` (set by the mspice-emu endpoint, MspiceEndpoint.cs): the
// engine answers with the voltage. The result is in DR after the
// conversion time (sampling time + 12 ADC clocks at 16 MHz).

using System;
using Antmicro.Renode.Core;
using Antmicro.Renode.Logging;
using Antmicro.Renode.Peripherals.Bus;
using Antmicro.Renode.Time;

namespace Antmicro.Renode.Peripherals.Analog
{
    public abstract class MspiceStm32AdcBase : IDoubleWordPeripheral, IKnownSize
    {
        protected MspiceStm32AdcBase(IMachine machine)
        {
            this.machine = (Machine)machine;
        }

        // Set by the endpoint: 12-bit result for `channel` now.
        public Func<int, uint> SampleProvider { get; set; }

        [DefaultInterrupt]
        public GPIO IRQ { get; } = new GPIO();

        public long Size => 0x400;

        public abstract uint ReadDoubleWord(long offset);

        public abstract void WriteDoubleWord(long offset, uint value);

        public virtual void Reset()
        {
            generation++;
            IRQ.Unset();
        }

        // Samples `channel` now and finishes the conversion after
        // `cycles` ADC clocks.
        protected void Convert(int channel, double cycles, Action<uint> done)
        {
            var value = SampleProvider != null ? SampleProvider(channel) : 0u;
            var gen = ++generation;
            var delayNs = (ulong)Math.Ceiling(cycles * 1e9 / ClockHz);
            machine.ScheduleAction(TimeInterval.FromNanoseconds(delayNs), _ =>
            {
                if(gen == generation)
                {
                    done(value);
                }
            }, "mspice-adc");
        }

        protected void Cancel()
        {
            generation++;
        }

        // Sampling time in ADC clocks for SMP code 0 to 7.
        protected static readonly double[] F4Sampling = { 3, 15, 28, 56, 84, 112, 144, 480 };
        protected static readonly double[] G0Sampling = { 1.5, 3.5, 7.5, 12.5, 19.5, 39.5, 79.5, 160.5 };

        private const double ClockHz = 16e6;

        private readonly Machine machine;
        private int generation;
    }

    // STM32F4 ADC1 at 0x40012000 (common registers at +0x300 are ignored).
    public class MspiceStm32F4Adc : MspiceStm32AdcBase
    {
        public MspiceStm32F4Adc(IMachine machine) : base(machine)
        {
            Reset();
        }

        public override void Reset()
        {
            base.Reset();
            sr = cr1 = cr2 = smpr1 = smpr2 = sqr1 = sqr3 = dr = 0;
        }

        public override uint ReadDoubleWord(long offset)
        {
            switch(offset)
            {
            case 0x00:
                return sr;
            case 0x04:
                return cr1;
            case 0x08:
                return cr2;
            case 0x0C:
                return smpr1;
            case 0x10:
                return smpr2;
            case 0x2C:
                return sqr1;
            case 0x34:
                return sqr3;
            case 0x4C:
                // Reading DR clears EOC.
                sr &= ~Eoc;
                UpdateInterrupt();
                return dr;
            default:
                return 0;
            }
        }

        public override void WriteDoubleWord(long offset, uint value)
        {
            switch(offset)
            {
            case 0x00:
                sr &= value | ~0x3Fu;
                break;
            case 0x04:
                cr1 = value;
                break;
            case 0x08:
                cr2 = value & ~Swstart;
                if((cr2 & Adon) == 0)
                {
                    Cancel();
                }
                else if((value & Swstart) != 0)
                {
                    Start();
                }
                break;
            case 0x0C:
                smpr1 = value;
                break;
            case 0x10:
                smpr2 = value;
                break;
            case 0x2C:
                sqr1 = value;
                break;
            case 0x34:
                sqr3 = value;
                break;
            default:
                this.Log(LogLevel.Warning, "Unhandled write to offset 0x{0:X}.", offset);
                break;
            }
            UpdateInterrupt();
        }

        private void Start()
        {
            var channel = (int)(sqr3 & 0x1F);
            var smpr = channel < 10 ? smpr2 : smpr1;
            var code = (smpr >> (3 * (channel % 10))) & 7;
            sr |= Strt;
            Convert(channel, F4Sampling[code] + 12, value =>
            {
                dr = value;
                sr |= Eoc;
                UpdateInterrupt();
                if((cr2 & Cont) != 0 && (cr2 & Adon) != 0)
                {
                    Start();
                }
            });
        }

        private void UpdateInterrupt()
        {
            IRQ.Set((sr & Eoc) != 0 && (cr1 & Eocie) != 0);
        }

        private const uint Eoc = 1u << 1;
        private const uint Strt = 1u << 4;
        private const uint Eocie = 1u << 5;
        private const uint Adon = 1u << 0;
        private const uint Cont = 1u << 1;
        private const uint Swstart = 1u << 30;

        private uint sr, cr1, cr2, smpr1, smpr2, sqr1, sqr3, dr;
    }

    // STM32G0 ADC at 0x40012400 (CCR at +0x308 is ignored).
    public class MspiceStm32G0Adc : MspiceStm32AdcBase
    {
        public MspiceStm32G0Adc(IMachine machine) : base(machine)
        {
            Reset();
        }

        public override void Reset()
        {
            base.Reset();
            isr = ier = cr = cfgr1 = cfgr2 = smpr = chselr = dr = 0;
        }

        public override uint ReadDoubleWord(long offset)
        {
            switch(offset)
            {
            case 0x00:
                return isr;
            case 0x04:
                return ier;
            case 0x08:
                return cr;
            case 0x0C:
                return cfgr1;
            case 0x10:
                return cfgr2;
            case 0x14:
                return smpr;
            case 0x28:
                return chselr;
            case 0x40:
                isr &= ~Eoc;
                UpdateInterrupt();
                return dr;
            default:
                return 0;
            }
        }

        public override void WriteDoubleWord(long offset, uint value)
        {
            switch(offset)
            {
            case 0x00:
                // rc_w1
                isr &= ~value;
                break;
            case 0x04:
                ier = value;
                break;
            case 0x08:
                // ADCAL ends at once; ADEN sets ADRDY; ADDIS clears ADEN.
                cr = value & ~(Adcal | Adstart | Adstp | Addis);
                if((value & Aden) != 0)
                {
                    isr |= Adrdy;
                }
                if((value & Addis) != 0)
                {
                    cr &= ~Aden;
                    isr &= ~Adrdy;
                    Cancel();
                }
                if((value & Adstp) != 0)
                {
                    Cancel();
                }
                if((value & Adstart) != 0 && (cr & Aden) != 0)
                {
                    Start();
                }
                break;
            case 0x0C:
                cfgr1 = value;
                break;
            case 0x10:
                cfgr2 = value;
                break;
            case 0x14:
                smpr = value;
                break;
            case 0x28:
                chselr = value;
                break;
            default:
                this.Log(LogLevel.Warning, "Unhandled write to offset 0x{0:X}.", offset);
                break;
            }
            UpdateInterrupt();
        }

        private void Start()
        {
            // CHSELRMOD = 0: bit mask, lowest channel first (one channel).
            var channel = 0;
            while(channel < 19 && (chselr & (1u << channel)) == 0)
            {
                channel++;
            }
            if(channel == 19)
            {
                return;
            }
            // SMPR: SMPSEL bit of the channel picks SMP1 or SMP2.
            var second = (smpr & (1u << (8 + channel))) != 0;
            var code = second ? (smpr >> 4) & 7 : smpr & 7;
            Convert(channel, G0Sampling[code] + 12.5, value =>
            {
                dr = value;
                isr |= Eoc | Eos;
                UpdateInterrupt();
                if((cfgr1 & Cont) != 0 && (cr & Aden) != 0)
                {
                    Start();
                }
            });
        }

        private void UpdateInterrupt()
        {
            IRQ.Set((isr & ier & 0x1F) != 0);
        }

        private const uint Adrdy = 1u << 0;
        private const uint Eoc = 1u << 2;
        private const uint Eos = 1u << 3;
        private const uint Aden = 1u << 0;
        private const uint Addis = 1u << 1;
        private const uint Adstart = 1u << 2;
        private const uint Adstp = 1u << 4;
        private const uint Adcal = 1u << 31;
        private const uint Cont = 1u << 13;

        private uint isr, ier, cr, cfgr1, cfgr2, smpr, chselr, dr;
    }
}
