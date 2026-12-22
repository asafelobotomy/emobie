set -eu
pacman -Syu --noconfirm --needed hyprland seatd mesa jq python foot ttf-dejavu >/dev/null
useradd -m -u "${SMOKE_UID:-1000}" tester; chmod 666 "$SMOKE_CARD"
SEATD_VTBOUND=0 seatd -u tester -l error &
cat > /tmp/hypr.lua <<L
hl.monitor({ output = "", mode = "1280x720", position = "auto", scale = 1 })
L
cat > /tmp/p.py <<'P'
import socket,json,os,subprocess,time
p=os.environ['XDG_RUNTIME_DIR']+'/hypr/'+os.environ['HYPRLAND_INSTANCE_SIGNATURE']+'/.socket.sock'
def send(r):
    s=socket.socket(socket.AF_UNIX); s.connect(p); s.sendall(r.encode()); b=b''
    while (d:=s.recv(65536)): b+=d
    return b.decode().strip()
f=subprocess.Popen(['foot','sleep','60']); 
for _ in range(50):
    c=[x for x in json.loads(send('j/clients')) if x['pid']==f.pid]
    if c: break
    time.sleep(.2)
a=c[0]['address']; now=lambda:[(x['floating'],x['pinned']) for x in json.loads(send('j/clients')) if x['address']==a]
pin=lambda:send(f'/eval hl.dispatch(hl.dsp.window.pin({{ window = "address:{a}" }}))')
print('keys',sorted(c[0])); print('start',now()); print('pin tiled',pin(),now())
print('float',send(f'/eval hl.dispatch(hl.dsp.window.float({{ action = "toggle", window = "address:{a}" }}))'),now())
print('pin',pin(),now()); print('unpin',pin(),now()); print('dispatch form',send(f'/dispatch pin address:{a}'),now())
f.kill()
P
chmod 644 /tmp/hypr.lua /tmp/p.py
su tester -c 'set -eu; rt=$(mktemp -d); export XDG_RUNTIME_DIR=$rt LIBSEAT_BACKEND=seatd LIBGL_ALWAYS_SOFTWARE=1
Hyprland -c /tmp/hypr.lua >/tmp/h.log 2>&1 & 
sleep 8; export HYPRLAND_INSTANCE_SIGNATURE=$(ls $rt/hypr | head -1) WAYLAND_DISPLAY=$(cd $rt; ls -d wayland-* | grep -v lock | head -1)
hyprctl version | head -1; hyprctl monitors -j | jq -e length >/dev/null; hyprctl output create headless || true
python /tmp/p.py || { tail -30 /tmp/h.log; exit 1; }'
