# Drafts for `tetris`

Files to copy into forks of the Denial trees once track B starts. They are drafts: nothing here has been built.

| File here | Goes to |
|---|---|
| `perpetua/device` | `linux-perpetua/devices/tetris/device` |
| `perpetua/kernel.config` | `linux-perpetua/devices/tetris/kernel.config` |
| `phonewave/device.toml` | `phonewave/devices/tetris/device.toml` |
| `phonewave/denial.service.d/tetris.conf` | `phonewave/devices/tetris/boot/tail/systemd/system/denial.service.d/tetris.conf` |

The DTS (`mt6878.dtsi`, `mt6878-nothing-tetris.dts`) is not drafted here: start from cmf-mainline's
`kernel/dts/mt6878-cmf-phone-1.dts` and perpetua's `mt6897.dtsi` (for the GPU/gpufreq node layout).
