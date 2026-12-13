#!/usr/bin/env python3
"""Program the front GC16B3C over i2c-4 for the capture bring-up.

On the host, cut the register tables out of Nothing's sensor driver:
  gc16b3c.py tables out/nothing-modules/mtkcam/imgsensor/src-v4l2/common/gc16b3c_mipi_raw/gc16b3_Sensor_setting.h DIR
On the phone (sensor powered by front-sensor-id.sh, in this order):
  gc16b3c.py init DIR/init.bin; gc16b3c.py init DIR/2304x1296.bin; insmod cmf_cam_tm_drv.ko csi=1 ...; gc16b3c.py on
Exposure 0x0202/0x0203 (lines), gain 0x0204/0x0205 (0x400 = 1x).
"""
import fcntl, os, re, sys


def tables(header, out):
    s = open(header).read()
    for name, file in (('gc16b3_init_setting', 'init.bin'),
                       ('gc16b3_2304x1296_30fps_addr_data', '2304x1296.bin')):
        body = s[s.index(name + '[] = {'):]
        body = re.sub(r'//[^\n]*', '', body[:body.index('};')])
        v = [int(x, 16) for x in re.findall(r'0x[0-9a-fA-F]+', body)]
        with open(os.path.join(out, file), 'wb') as f:
            for a, d in zip(v[0::2], v[1::2]):
                f.write(bytes([a >> 8, a & 0xff, d]))


def main():
    cmd = sys.argv[1]
    if cmd == 'tables':
        return tables(sys.argv[2], sys.argv[3])
    fd = os.open('/dev/i2c-4', os.O_RDWR)
    fcntl.ioctl(fd, 0x0706, 0x10)  # I2C_SLAVE_FORCE

    def wr(a, v):
        os.write(fd, bytes([a >> 8, a & 0xff, v]))

    def rd(a):
        os.write(fd, bytes([a >> 8, a & 0xff]))
        return os.read(fd, 1)[0]

    if cmd == 'init':
        assert (rd(0x3f0), rd(0x3f1)) == (0x16, 0xb3), 'not a GC16B3'
        t = open(sys.argv[2], 'rb').read()
        for k in range(0, len(t), 3):
            wr(t[k] << 8 | t[k + 1], t[k + 2])
        print('wrote', len(t) // 3)
    elif cmd == 'on':
        wr(0x100, 0x01)
    elif cmd == 'off':
        wr(0x100, 0x80)
    elif cmd == 'rd':
        print(' '.join('%02x' % rd(int(a, 16)) for a in sys.argv[2:]))
    elif cmd == 'wr':
        wr(int(sys.argv[2], 16), int(sys.argv[3], 16))


main()
