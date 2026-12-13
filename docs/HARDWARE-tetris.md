# Hardware (CMF Phone 1, A015, `tetris`)

Source column: **P** = already in linux-perpetua v7.3, **C** = cmf-mainline patch number, **OOT** = out-of-tree vendor
code in cmf-mainline, **T2** = Serlk's Titan 2 work (same SoC), **—** = nobody has it.

| Part | Component | Mainline driver | Source |
|---|---|---|---|
| SoC | MT6878 (Dimensity 7300), 4×A78 2.5 GHz + 4×A55 | pinctrl-mt6878 | P (pinctrl only) |
| Clocks | topckgen, mm, mdp, gce, ccif, display gates/voter | clk-mt6878-* | C 0001, 0002 |
| Power domains | display, modem, connectivity, MFG (GPU) | mtk-pm-domains, mt6878 tables | C 0003 |
| Memory | SMI larbs | mtk-smi-mt6878 | C 0004 |
| PMICs | MT6363 (main), MT6369, MT6685 (RTC/audio clock), MT6375 (charger/gauge/TCPC) | mt6363-regulator (P), mt636x-rf-regulator (C 0005), rtc-mt6685 (C 0015/0016), mt6375 MFD + charger + tcpci (P), battery (C 0011) | P + C |
| SPMI | PMIF | spmi-mtk-pmif | P + C 0005 fixes |
| GPU | Mali-G615 MC2 (Valhall CSF) | panthor + GPUEB mailbox/gpufreq | P (panthor, mailbox) + C 0001/0003/0006 |
| Display | 1080×2400 AMOLED Samsung s6e8fc3x02, DSI + DSC | mediatek-drm, phy-mtk-mipi-dsi-mt6878, panel-samsung-s6e8fc3x02 | C 0007, 0008, 0019 |
| Touch | FocalTech FT3519 | edt-ft5x06 | P + C 0010 |
| Keys | Power + Vol Up on MT6363, Vol Down GPIO | mt6363-keys / mtk-pmic-keys, gpio-keys | C 0010 |
| Storage | UFS 2.2 (SK hynix), microSD | ufs-mediatek, mtk-sd | P + C 0009 |
| Wi-Fi / BT | MT6878 connsys, Wi-Fi 6 2×2, BT 5.3 | vendor gen4m + BT driver | OOT (open: perpetua's consys/mt7921) |
| Modem | integrated 5G (CCCI over CCIF, DPMAIF) | mtk_ccci (P has a version), ModemManager mtk-ccci plugin | P + C 0006, 0012 + T2 |
| Audio | MT6878 AFE, MT6685 codec, AW88261 amp | mt6878-afe, mt6369 codec, aw88261 | C 0013, 0014 (aw88261 in P) |
| Sensors | ICM4N607 accel, LTR569 light, behind SCP | cmf-scp-sensors (iio) | C 0017, 0018 |
| Battery | MT6375 gauge | cmf-mt6375-battery | C 0011 |
| Cameras | front GC16B3C, rear 50 MP Sony | — (front experimental, unpublished) | — / T2 has an MT6878 ISP path |
| Fingerprint | under display | — | T2 has a TEE route |
| GNSS | via connsys | — | T2 |
| NFC | | — | — |
| Haptics | | not tested | phonewave hapticd once a driver exists |

Run `tools/patch-coverage.sh` to recompute the P column against a perpetua checkout.
