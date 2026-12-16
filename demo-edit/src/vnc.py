"""Minimal RFB client for cmf-vnc: tap/swipe/key in full-res phone px (1080x2400).
usage: vnc.py tap X Y | swipe X1 Y1 X2 Y2 MS | hold X Y ms | key KEYSYM_HEX | sleep S ... (chainable)"""
import socket, struct, sys, time
SC = 0.5
s = socket.create_connection(('10.77.71.2', 5900))
s.recv(12); s.sendall(b'RFB 003.008\n')
n = s.recv(1)[0]; s.recv(n); s.sendall(b'\x01'); s.recv(4)  # security None
s.sendall(b'\x01'); hdr = s.recv(24); nl = struct.unpack('>I', hdr[20:24])[0]; s.recv(nl)
time.sleep(1.2)  # cmf-vnc makes its uinput touch per connection; let the compositor pick it up
def ptr(btn, x, y): s.sendall(struct.pack('>BBHH', 5, btn, int(x*SC), int(y*SC)))
a = sys.argv[1:]; i = 0
while i < len(a):
    c = a[i]
    if c == 'tap':
        x, y = float(a[i+1]), float(a[i+2]); ptr(1, x, y); time.sleep(.06); ptr(0, x, y); i += 3
    elif c in ('swipe', 'hold'):
        if c == 'hold': x1 = x2 = float(a[i+1]); y1 = y2 = float(a[i+2]); ms = float(a[i+3]); i += 4
        else:
            x1, y1, x2, y2, ms = map(float, a[i+1:i+6]); i += 6
        steps = max(2, int(ms/12))
        for k in range(steps+1):
            t = k/steps; e = t*t*(3-2*t) if c == 'swipe' else t
            ptr(1, x1+(x2-x1)*e, y1+(y2-y1)*e); time.sleep(ms/1000/steps)
        ptr(0, x2, y2)
    elif c == 'key':
        k = int(a[i+1], 16); s.sendall(struct.pack('>BBxxI', 4, 1, k)); time.sleep(.05); s.sendall(struct.pack('>BBxxI', 4, 0, k)); i += 2
    elif c == 'sleep': time.sleep(float(a[i+1])); i += 2
    else: sys.exit('bad cmd ' + c)
time.sleep(.1)
