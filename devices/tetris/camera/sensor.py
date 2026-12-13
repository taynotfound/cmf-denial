#!/usr/bin/env python3
"""Program a camera sensor over i2c for the capture bring-up.

On the host, cut register tables ({addr, value} arrays) out of Nothing's sensor driver:
  sensor.py tables SOURCE OUT.bin ARRAY [ARRAY...]
    front: .../gc16b3c_mipi_raw/gc16b3_Sensor_setting.h gc16b3_init_setting gc16b3_2304x1296_30fps_addr_data
    rear:  .../imx882_mipi_raw/imx882mipiraw_Sensor.c imx882_init_setting imx882_custom2_setting
On the phone, with the sensor powered (cam-power.sh):
  sensor.py BUS ADDR write TABLE.bin | rd REG... | wr REG VAL
  front: BUS 4 ADDR 0x10, ID 0x03f0 = 16 b3, stream 0x0100 = 1 (0x80 = standby)
  rear:  BUS 8 ADDR 0x1a, ID 0x0016, stream 0x0100 = 1 (0 = standby)
Front exposure 0x0202/0x0203 (lines), gain 0x0204/0x0205 (0x400 = 1x).
"""
import fcntl, os, re, sys


def tables(src, out, names):
    s = open(src).read()
    with open(out, 'wb') as f:
        for name in names:
            body = s[s.index(name + '[] = {'):]
            body = re.sub(r'//[^\n]*', '', body[:body.index('};')])
            v = [int(x, 16) for x in re.findall(r'0x[0-9a-fA-F]+', body)]
            for a, d in zip(v[0::2], v[1::2]):
                f.write(bytes([a >> 8, a & 0xff, d]))


def main():
    if sys.argv[1] == 'tables':
        return tables(sys.argv[2], sys.argv[3], sys.argv[4:])
    bus, addr, cmd = sys.argv[1], int(sys.argv[2], 0), sys.argv[3]
    fd = os.open('/dev/i2c-' + bus, os.O_RDWR)
    fcntl.ioctl(fd, 0x0706, addr)  # I2C_SLAVE_FORCE

    def wr(a, v):
        os.write(fd, bytes([a >> 8, a & 0xff, v]))

    def rd(a):
        os.write(fd, bytes([a >> 8, a & 0xff]))
        return os.read(fd, 1)[0]

    if cmd == 'write':
        t = open(sys.argv[4], 'rb').read()
        for k in range(0, len(t), 3):
            wr(t[k] << 8 | t[k + 1], t[k + 2])
        print('wrote', len(t) // 3)
    elif cmd == 'rd':
        print(' '.join('%02x' % rd(int(a, 16)) for a in sys.argv[4:]))
    elif cmd == 'wr':
        wr(int(sys.argv[4], 16), int(sys.argv[5], 16))


main()
