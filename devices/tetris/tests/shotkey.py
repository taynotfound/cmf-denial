"""Power + Volume Down together through a temporary uinput device: Denial's screenshot chord."""
import fcntl, os, struct, time
UI_SET_EVBIT, UI_SET_KEYBIT, UI_DEV_CREATE, UI_DEV_DESTROY = 0x40045564, 0x40045565, 0x5501, 0x5502
EV_SYN, EV_KEY, KEY_POWER, KEY_VOLUMEDOWN = 0, 1, 116, 114
fd = os.open("/dev/uinput", os.O_WRONLY | os.O_NONBLOCK)
fcntl.ioctl(fd, UI_SET_EVBIT, EV_KEY)
for k in (KEY_POWER, KEY_VOLUMEDOWN):
    fcntl.ioctl(fd, UI_SET_KEYBIT, k)
os.write(fd, b"tetris-shotkey".ljust(80, b"\0") + struct.pack("<HHHHi", 6, 1, 1, 1, 0) + b"\0" * (4 * 64 * 4))
fcntl.ioctl(fd, UI_DEV_CREATE); time.sleep(0.6)
def ev(t, c, v): os.write(fd, struct.pack("llHHi", 0, 0, t, c, v))
ev(EV_KEY, KEY_VOLUMEDOWN, 1); ev(EV_SYN, 0, 0); time.sleep(0.03)
ev(EV_KEY, KEY_POWER, 1); ev(EV_SYN, 0, 0); time.sleep(0.35)
ev(EV_KEY, KEY_POWER, 0); ev(EV_KEY, KEY_VOLUMEDOWN, 0); ev(EV_SYN, 0, 0)
time.sleep(0.5); fcntl.ioctl(fd, UI_DEV_DESTROY); os.close(fd)
