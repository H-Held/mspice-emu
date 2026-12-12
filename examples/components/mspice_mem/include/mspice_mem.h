// SPDX-License-Identifier: GPL-2.0-or-later
// Copyright 2026 The MSpice Authors
//
// mspice_mem (emu#022 R4): memory report for `mspice-emu serve`. Call
// mspice_mem_start() first in app_main. From then on the idle hook of CPU 0
// prints on UART0, at most every 10 ms and only when a value changed:
//
//   mspice-mem v1 internal_free=<n> internal_min=<n> spiram_cfg=<0|1>
//   spiram_total=<n> spiram_free=<n> spiram_min=<n> main_stack_min=<n>
//
// (one line). Bytes. internal_min and spiram_min: heap high-water mark
// (lowest free ever); main_stack_min: stack high-water mark of the task
// that called mspice_mem_start() (0 after it ended). On a real board the
// same lines appear on the serial console.

#pragma once

void mspice_mem_start(void);
