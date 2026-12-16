// DESTROY IT ALL // DENIAL on CMF Phone 1 — demo edit 2. Deterministic: window.renderFrame(f) draws frame f of the edit.
import * as THREE from 'three';
import { RoundedBoxGeometry } from 'three/addons/geometries/RoundedBoxGeometry.js';
import { RoomEnvironment } from 'three/addons/environments/RoomEnvironment.js';
import { EffectComposer } from 'three/addons/postprocessing/EffectComposer.js';
import { RenderPass } from 'three/addons/postprocessing/RenderPass.js';
import { UnrealBloomPass } from 'three/addons/postprocessing/UnrealBloomPass.js';
import { ShaderPass } from 'three/addons/postprocessing/ShaderPass.js';
import { OutputPass } from 'three/addons/postprocessing/OutputPass.js';

const P = new URLSearchParams(location.search);
const W = +P.get('w') || 1920, H = +P.get('h') || 1080, ASP = W / H, PORT = ASP < 1;
const FPS = 60;
const ORANGE = new THREE.Color('#ff6a13'), WHITE = new THREE.Color('#ffffff');
const audio = await (await fetch('audio.json')).json();
const DUR = audio.A1 - audio.A0;
const BEAT = 0.6908, BAR0 = 0.022, bar = n => BAR0 + n * 4 * BEAT; // snare on every bar line
const BREAK0 = 5.4, DROP = 11.074, ROLL1 = 13.837, END = 34.294;    // bass leaves, the slam, 808 roll ends, cut to black
const kicks = audio.kicks.filter(([t, s]) => !(t > BREAK0 && t < DROP - 0.01) && s > 0.15);
const snares = audio.snares.filter(([t]) => !(t > BREAK0 + 0.3 && t < DROP - 0.01));
const rollKicks = audio.kicks.map(([t]) => t).filter(t => t > DROP + 0.2 && t < ROLL1 - 0.05);

// ---------- helpers ----------
const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const lerp = (a, b, t) => a + (b - a) * t;
const ease = t => { t = clamp(t); return t * t * (3 - 2 * t); };
const eOut = t => 1 - Math.pow(1 - clamp(t), 3);
const eIn = t => Math.pow(clamp(t), 3);
const env = (list, T, decay) => list.reduce((a, [t, s]) => t <= T && T - t < decay * 6 ? a + s * Math.exp(-(T - t) / decay) : a, 0);
const band = (name, T) => audio[name][clamp(Math.round(T * FPS), 0, audio[name].length - 1)];
const hash = n => { const x = Math.sin(n * 127.1 + 311.7) * 43758.5453; return x - Math.floor(x); };
const noise = (t, s) => Math.sin(t * 13.1 + s) * 0.5 + Math.sin(t * 29.7 + s * 2.3) * 0.3 + Math.sin(t * 57.3 + s * 4.1) * 0.2;

// ---------- renderer ----------
const renderer = new THREE.WebGLRenderer({ antialias: true, preserveDrawingBuffer: true });
renderer.setPixelRatio(1); renderer.setSize(W, H);
renderer.toneMapping = THREE.ACESFilmicToneMapping; renderer.toneMappingExposure = 1.05;
document.body.appendChild(renderer.domElement);
const scene = new THREE.Scene(); scene.background = new THREE.Color('#030303');
scene.environment = new THREE.PMREMGenerator(renderer).fromScene(new RoomEnvironment(), 0.04).texture;
scene.environmentIntensity = 0.5;
const camera = new THREE.PerspectiveCamera(PORT ? 44 : 30, ASP, 0.05, 200);
const key = new THREE.DirectionalLight(0xffffff, 1.6); key.position.set(2, 3, 4); scene.add(key);
const rim = new THREE.PointLight(0xff6a13, 30, 12); rim.position.set(-2.5, 1.5, -1.5); scene.add(rim);
const rim2 = new THREE.PointLight(0xff6a13, 15, 12); rim2.position.set(2.5, -2, -1); scene.add(rim2);

// ---------- footage textures ----------
// clip -> [first extracted second of the raw recording, frame count]; frames are 30 fps
const CLIPS = { '19_lock': [0, 384], '11_notify': [1.4, 96], '12_launch': [1.9, 60], '18_fastfetch': [1.3, 87], '02_drawer': [1.8, 54], '09_qs': [2.0, 57], '15_shade': [2.0, 57], '10_assist': [2.5, 63], '13_weather': [2.3, 69], '17_overview': [2.1, 57], '14_stopwatch': [2.4, 159], '04_calc': [2.4, 30], '05_sensors': [2.4, 30], '16_pages': [2.5, 42] };
const tex = {}, loaded = {};
for (const c in CLIPS) { tex[c] = new THREE.Texture(); tex[c].colorSpace = THREE.SRGBColorSpace; tex[c].minFilter = THREE.LinearFilter; tex[c].generateMipmaps = false; }
const want = {}; // clip -> frame index this frame
// c: seconds in the raw recording
function need(clip, c) { const [a, n] = CLIPS[clip]; want[clip] = clamp(Math.round((c - a) * 30), 0, n - 1); return tex[clip]; }
async function loadWanted() {
  await Promise.all(Object.entries(want).map(async ([c, i]) => {
    if (loaded[c] === i) return;
    const b = await (await fetch(`clips/${c}/${String(i + 1).padStart(4, '0')}.jpg`)).blob();
    const bmp = await createImageBitmap(b, { imageOrientation: 'flipY' });
    tex[c].image?.close?.(); tex[c].image = bmp; tex[c].flipY = false; tex[c].needsUpdate = true; loaded[c] = i;
  }));
  for (const k in want) delete want[k];
}

// ---------- phone ----------
const PW = 1.0, PH = 2.2, PD = 0.085, SW = 0.93, SH = SW * 2400 / 1080;
const bodyMat = new THREE.MeshStandardMaterial({ color: '#141414', metalness: 0.7, roughness: 0.32 });
const accentMat = new THREE.MeshStandardMaterial({ color: ORANGE, metalness: 0.4, roughness: 0.35, emissive: ORANGE, emissiveIntensity: 0.25 });
function roundRect(w, h, r) {
  const s = new THREE.Shape(), x = -w / 2, y = -h / 2;
  s.moveTo(x + r, y); s.lineTo(x + w - r, y); s.quadraticCurveTo(x + w, y, x + w, y + r); s.lineTo(x + w, y + h - r);
  s.quadraticCurveTo(x + w, y + h, x + w - r, y + h); s.lineTo(x + r, y + h); s.quadraticCurveTo(x, y + h, x, y + h - r);
  s.lineTo(x, y + r); s.quadraticCurveTo(x, y, x + r, y);
  const g = new THREE.ShapeGeometry(s, 12), p = g.attributes.position, uv = g.attributes.uv;
  for (let i = 0; i < p.count; i++) uv.setXY(i, (p.getX(i) - x) / w, (p.getY(i) - y) / h);
  return g;
}
const screenGeo = roundRect(SW, SH, 0.07);
function makePhone() {
  const g = new THREE.Group();
  g.add(new THREE.Mesh(new RoundedBoxGeometry(PW, PH, PD, 6, 0.09), bodyMat));
  const scr = new THREE.Mesh(screenGeo, new THREE.MeshBasicMaterial({ color: 0xffffff, toneMapped: false, map: tex['19_lock'] }));
  scr.position.z = PD / 2 + 0.001; g.add(scr); g.userData.screen = scr;
  // back: CMF's corner dial and four screws, orange
  const dial = new THREE.Mesh(new THREE.CylinderGeometry(0.09, 0.09, 0.03, 32), accentMat);
  dial.rotation.x = Math.PI / 2; dial.position.set(-0.32, -0.88, -PD / 2 - 0.01); g.add(dial);
  for (const [sx, sy] of [[-0.4, 0.98], [0.4, 0.98], [-0.4, -0.98], [0.4, -0.98]]) {
    const s = new THREE.Mesh(new THREE.CylinderGeometry(0.025, 0.025, 0.02, 12), accentMat);
    s.rotation.x = Math.PI / 2; s.position.set(sx, sy, -PD / 2 - 0.006); g.add(s);
  }
  const cam = new THREE.Mesh(new THREE.CylinderGeometry(0.13, 0.13, 0.03, 32), bodyMat);
  cam.rotation.x = Math.PI / 2; cam.position.set(-0.28, 0.85, -PD / 2 - 0.012); g.add(cam);
  return g;
}
const phone = makePhone(); scene.add(phone);
const grid = new THREE.Group(); scene.add(grid);
const GRID_CLIPS = ['02_drawer', '09_qs', '10_assist', '13_weather', '17_overview', '14_stopwatch', '04_calc', '05_sensors', '15_shade', '16_pages', '12_launch', '11_notify'];
for (let i = 0; i < 25; i++) {
  const p = makePhone(); p.userData.screen.material = p.userData.screen.material.clone();
  p.userData.clip = GRID_CLIPS[i % GRID_CLIPS.length]; p.userData.i = i; grid.add(p);
}

// ---------- dot shaders ----------
const dotVert = `
uniform float uSize, uAssemble, uTime, uScatter, uH, uWord; attribute vec3 target; attribute float seed; attribute float hot;
varying float vHot; varying float vA;
void main(){
  float d = clamp((uAssemble - seed*0.5) * 2.0, 0.0, 1.0); d = d*d*(3.0-2.0*d);
  vec3 sc = target * (1.0 + uScatter*2.0) + normalize(position + 0.001) * uScatter * 3.0;
  vec3 p = mix(position, target, d); p = mix(p, sc, clamp(uScatter,0.0,1.0)*d);
  vHot = hot; vA = d > 0.0 || uAssemble < 0.0 ? 1.0 : 0.6;
  vec4 mv = modelViewMatrix * vec4(p, 1.0); gl_Position = projectionMatrix * mv;
  gl_PointSize = uSize * (uWord > 0.5 ? 1.0 : 0.6 + 0.8*seed) * projectionMatrix[1][1] * uH * 0.5 / -mv.z;
}`;
const dotFrag = `
uniform vec3 uColA, uColB; uniform float uOpacity; varying float vHot; varying float vA;
void main(){ vec2 c = gl_PointCoord - 0.5; float r = length(c); if (r > 0.5) discard;
  float a = smoothstep(0.5, 0.25, r) * uOpacity * vA; gl_FragColor = vec4(mix(uColA, uColB, vHot) * a, a); }`;
function dotMat(size, a = ORANGE, b = WHITE) {
  return new THREE.ShaderMaterial({ vertexShader: dotVert, fragmentShader: dotFrag, transparent: true, depthWrite: false, blending: THREE.AdditiveBlending,
    uniforms: { uSize: { value: size }, uAssemble: { value: -1 }, uTime: { value: 0 }, uScatter: { value: 0 }, uOpacity: { value: 1 }, uH: { value: H }, uWord: { value: 0 }, uColA: { value: a.clone() }, uColB: { value: b.clone() } } });
}
function points(pos, tgt, size, hot) {
  const g = new THREE.BufferGeometry(), n = pos.length / 3;
  g.setAttribute('position', new THREE.Float32BufferAttribute(pos, 3));
  g.setAttribute('target', new THREE.Float32BufferAttribute(tgt || pos, 3));
  g.setAttribute('seed', new THREE.Float32BufferAttribute(Float32Array.from({ length: n }, (_, i) => hash(i * 1.37)), 1));
  g.setAttribute('hot', new THREE.Float32BufferAttribute(hot || Float32Array.from({ length: n }, (_, i) => hash(i * 7.1) > 0.85 ? 1 : 0), 1));
  const p = new THREE.Points(g, dotMat(size)); p.frustumCulled = false; return p;
}
// tunnel: dots on a cylinder around the z axis, scrolled toward the camera
const TUN_N = 9000, TUN_L = 60, tunPos = [];
for (let i = 0; i < TUN_N; i++) { const a = Math.floor(hash(i) * 48) / 48 * Math.PI * 2, z = Math.floor(hash(i + 0.5) * 240) / 240 * TUN_L; tunPos.push(Math.cos(a) * 4.5, Math.sin(a) * 4.5, -z); }
const tunnel = points(tunPos, null, 0.07); scene.add(tunnel);
// floor of dots
const floorPos = [];
for (let x = -40; x <= 40; x++) for (let z = -60; z <= 6; z++) floorPos.push(x * 0.35, -2.2, z * 0.35);
const floor = points(floorPos, null, 0.04); scene.add(floor);
// dust
const dustPos = []; for (let i = 0; i < 2500; i++) dustPos.push((hash(i) - 0.5) * 30, (hash(i + 3) - 0.5) * 20, -hash(i + 7) * 30 + 4);
const dust = points(dustPos, null, 0.025); scene.add(dust);
// shockwave ring
const ringPos = []; for (let k = 0; k < 4; k++) for (let i = 0; i < 400; i++) { const a = i / 400 * Math.PI * 2, r = 1 + k * 0.04; ringPos.push(Math.cos(a) * r, Math.sin(a) * r, 0); }
const ring = points(ringPos, null, 0.06); scene.add(ring);

// dot-matrix words, sampled from a canvas
const words = {};
function word(str, width) {
  const k = str + width; if (words[k]) return words[k];
  const c = document.createElement('canvas'), cols = Math.max(80, str.length * 12), rows = 19; c.width = cols; c.height = rows;
  const x = c.getContext('2d'); x.fillStyle = '#fff'; x.font = `bold ${rows - 3}px monospace`; x.textBaseline = 'middle'; x.textAlign = 'center';
  const tw = x.measureText(str).width, sc = Math.min(1, (cols - 2) / tw);
  x.setTransform(sc, 0, 0, 1, cols / 2, rows / 2); x.fillText(str, 0, 0);
  const d = x.getImageData(0, 0, cols, rows).data, tgt = [], pos = [], hot = [];
  const used = tw * sc / cols, step = width / (cols * used);
  for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) if (d[(j * cols + i) * 4 + 3] > 140) {
    const n = tgt.length; tgt.push((i - cols / 2) * step, (rows / 2 - j) * step, 0);
    pos.push((hash(n) - 0.5) * 14, (hash(n + 1) - 0.5) * 10, -hash(n + 2) * 12 + 4); hot.push(hash(n + 5) > 0.7 ? 1 : 0);
  }
  const p = points(pos, tgt, 0.8 * step, hot); p.material.uniforms.uWord.value = 1; p.visible = false; scene.add(p); words[k] = p; return p;
}

// ---------- full-frame footage scene (ortho) ----------
const flatScene = new THREE.Scene(), flatCam = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
const flatMat = new THREE.ShaderMaterial({
  uniforms: { tex: { value: null }, uAsp: { value: ASP }, uTexAsp: { value: 1080 / 2400 }, uZoom: { value: 1 }, uPan: { value: new THREE.Vector2() }, uKick: { value: 0 }, uTime: { value: 0 } },
  vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = vec4(position.xy, 0.0, 1.0); }',
  fragmentShader: `
  uniform sampler2D tex; uniform float uAsp, uTexAsp, uZoom, uKick, uTime; uniform vec2 uPan; varying vec2 vUv;
  vec3 tx(vec2 u){ return texture2D(tex, clamp(u, 0.001, 0.999)).rgb; }
  void main(){
    vec2 p = (vUv - 0.5) * vec2(uAsp, 1.0);                     // screen space, height = 1
    float h = ${PORT ? '1.0 / min(1.0, uAsp / uTexAsp)' : '0.94'};   // footage height (cover in 9:16, tall centre panel in 16:9)
    h *= uZoom; vec2 q = p / vec2(h * uTexAsp, h) + 0.5 + uPan;
    // halftone dots of the same footage behind, bigger and dimmer
    float cell = 0.018; vec2 g = (floor(p / cell) + 0.5) * cell; vec2 bq = g / vec2(1.35 * uTexAsp, 1.35) + 0.5 + uPan * 0.5;
    vec3 bc = tx(bq); float lum = dot(bc, vec3(0.3, 0.6, 0.1));
    float dotr = length(p - g) / cell; vec3 bg = mix(vec3(1.0, 0.42, 0.07), vec3(1.0), step(0.75, lum)) * smoothstep(0.5, 0.35, dotr) * (0.12 + lum * 0.9) * (0.55 + uKick * 0.6);
    vec2 cq = abs(q - 0.5) - 0.5 + 0.035; float rr = length(max(cq, 0.0)) / 0.035;        // rounded corners
    float inside = step(max(q.x, q.y), 1.0) * step(0.0, min(q.x, q.y)) * smoothstep(1.0, 0.9, rr);
    vec3 col = mix(bg, tx(q) * (1.0 + uKick * 0.35), inside);
    gl_FragColor = vec4(col, 1.0);
  }` });
flatScene.add(new THREE.Mesh(new THREE.PlaneGeometry(2, 2), flatMat));

// ---------- post ----------
const composer = new EffectComposer(renderer); composer.setPixelRatio(1); composer.setSize(W, H);
const rp = new RenderPass(scene, camera); composer.addPass(rp);
const bloom = new UnrealBloomPass(new THREE.Vector2(W, H), 0.85, 0.55, 0.18); composer.addPass(bloom);
composer.addPass(new OutputPass());
const fin = new ShaderPass({
  uniforms: { tDiffuse: { value: null }, uRgb: { value: 0 }, uFlash: { value: 0 }, uFlashCol: { value: new THREE.Color(1, 1, 1) }, uInv: { value: 0 }, uSeed: { value: 0 }, uAsp: { value: ASP }, uBlack: { value: 0 }, uSlice: { value: 0 } },
  vertexShader: 'varying vec2 vUv; void main(){ vUv = uv; gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0); }',
  fragmentShader: `
  uniform sampler2D tDiffuse; uniform float uRgb, uFlash, uInv, uSeed, uAsp, uBlack, uSlice; uniform vec3 uFlashCol; varying vec2 vUv;
  float h(vec2 p){ return fract(sin(dot(p, vec2(12.9898, 78.233)) + uSeed) * 43758.5453); }
  void main(){
    vec2 uv = vUv;
    float band = floor(uv.y * 24.0); float sl = step(0.82, h(vec2(band, 1.0))) * uSlice; uv.x += (h(vec2(band, 2.0)) - 0.5) * 0.12 * sl;
    vec2 d = (uv - 0.5) * uRgb * 0.035;
    vec3 c = vec3(texture2D(tDiffuse, uv + d).r, texture2D(tDiffuse, uv).g, texture2D(tDiffuse, uv - d).b);
    vec2 v = (vUv - 0.5) * vec2(uAsp, 1.0); c *= 1.0 - smoothstep(0.45, 1.1, length(v)) * 0.55;
    c += (h(vUv * 931.0) - 0.5) * 0.045;
    c = mix(c, 1.0 - c, uInv); c = mix(c, uFlashCol, clamp(uFlash, 0.0, 1.0)); c *= 1.0 - uBlack;
    gl_FragColor = vec4(c, 1.0);
  }` });
composer.addPass(fin);

// ---------- shot list (edit time, s) ----------
// kind: A full-frame footage, B 3D phone, C phone wall, D dot word, E the break, R the 808 roll, F outro.
// Footage timing: `map` is a list of [edit time, recording second] keys, played at 1x outside them; the short form
// {act, at} puts recording second `act` (the moment the UI action lands) on edit time `at` (a beat).
// `done` is the recording second by which the action has finished: a cut before it throws at load (no early cuts).
const S = (t, kind, o = {}) => ({ t, kind, ...o });
const HB = 2 * BEAT; // half a bar
const STUTTER = [[2.3, 2.7], [4.15, 4.45]]; // the song's stutter gaps: freeze + slice
const shots = [
  S(0, 'B', { clip: '19_lock', cam: 'reveal', map: [[0, 0.6], [1.159, 1.53], [2.3, 2.67], [2.7, 2.67]] }),            // lock face snaps on, on the kick
  S(bar(1), 'A', { clip: '19_lock', map: [[bar(1), 2.0], [4.15, 3.37], [4.45, 3.37], [5.3, 4.47]], zoom: [1.0, 2.2], pan: [0, 0.27] }), // push into the dot clock; it dissolves as the bass leaves
  S(bar(2), 'E', { clip: '14_stopwatch', map: [[bar(2), 2.6]] }),                                                     // silence: the stopwatch starts
  S(bar(3), 'A', { clip: '14_stopwatch', map: [[bar(3), 5.4], [DROP, 7.6]], zoom: [2.6, 3.4], pan: [0, 0.345], fade: [10.3, DROP - 0.124] }),
  S(DROP, 'A', { clip: '19_lock', map: [[DROP, 7.97], [11.2, 8.03], [11.38, 9.62], [11.434, 9.7]], zoom: [1.3, 1.0], drop: true, done: 9.65 }), // THE SLAM: unlock seam
  S(11.434, 'R'),                                                                                                      // 808 roll: new screen on every kick
  S(ROLL1, 'B', { clip: '11_notify', act: 2.3, at: ROLL1 + BEAT, done: 3.8, cam: 'notif' }),                             // notification + edge light
  S(bar(6), 'A', { clip: '02_drawer', act: 2.6, at: bar(6) + 0.55, done: 3.2, zoom: [1.15, 1.0] }),                    // drawer builds on its dots
  S(bar(6) + HB, 'B', { clip: '12_launch', act: 2.68, at: bar(6) + HB + 0.6, done: 3.4, cam: 'dock' }),               // launch burst from the dock
  S(bar(7), 'A', { clip: '18_fastfetch', act: 1.8, at: bar(7) - 0.15, done: 2.2, zoom: [1.0, 1.12], pan: [0, 0.05] }),
  S(bar(7) + HB, 'D', { word: 'NO ANDROID', clip: '18_fastfetch', c: 3.0 }),
  S(bar(8), 'B', { clip: '09_qs', act: 2.8, at: bar(8) + 0.5, done: 3.6, cam: 'orbitFast' }),
  S(bar(8) + HB, 'A', { clip: '15_shade', act: 2.75, at: bar(8) + HB + 0.45, done: 3.6, zoom: [1.0, 1.1] }),
  S(bar(9), 'C', { cam: 'wallSpin' }),
  S(bar(9) + HB, 'A', { clip: '10_assist', act: 3.2, at: bar(9) + HB + 0.35, done: 4.1, zoom: [1.1, 1.0] }),            // assistant sheet + edge light
  S(bar(10), 'B', { clip: '13_weather', act: 2.95, at: bar(10) + 0.4, done: 3.6, cam: 'macro' }),
  S(bar(10) + HB, 'A', { clip: '17_overview', act: 2.72, at: bar(10) + HB + 0.4, done: 3.6, zoom: [1.0, 1.15] }),
  S(bar(11), 'F', { clip: '19_lock', map: [[bar(11), 9.9], [bar(12) - 0.001, 12.5], [bar(12), 1.53]] }),              // outro: home, then it locks on the last snare
];
shots.forEach((s, i) => s.t1 = shots[i + 1]?.t ?? DUR);
// the roll: [clip, recording second] per kick, each mid-animation
const ROLL = [['19_lock', 11.2], ['11_notify', 2.7], ['02_drawer', 3.15], ['10_assist', 3.6], ['09_qs', 3.45], ['04_calc', 2.9],
  ['13_weather', 3.3], ['05_sensors', 2.9], ['17_overview', 3.35], ['16_pages', 3.0], ['14_stopwatch', 6.0], ['15_shade', 3.45]];

function clipT(sh, T) {
  const k = sh.map || [[sh.at, sh.act]]; let i = -1;
  for (let j = 0; j < k.length; j++) if (k[j][0] <= T) i = j;
  if (i < 0) return k[0][1] - (k[0][0] - T);
  if (i === k.length - 1) return k[i][1] + (T - k[i][0]);
  const [t0, c0] = k[i], [t1, c1] = k[i + 1]; return t1 === t0 ? c1 : lerp(c0, c1, (T - t0) / (t1 - t0));
}
{ // self-check: every footage shot stays inside its frames and is not cut before its action is done
  const err = [];
  for (const sh of shots) {
    if (!sh.clip || sh.kind === 'D') continue;
    const [a, n] = CLIPS[sh.clip], c0 = clipT(sh, sh.t), c1 = clipT(sh, sh.t1 - 1 / FPS);
    if (c0 < a - 0.04 || c1 > a + n / 30 + 0.04) err.push(`${sh.t.toFixed(2)} ${sh.clip}: needs ${c0.toFixed(2)}-${c1.toFixed(2)}, have ${a}-${(a + n / 30).toFixed(2)}`);
    if (sh.done && c1 < sh.done) err.push(`${sh.t.toFixed(2)} ${sh.clip}: cut at ${c1.toFixed(2)} before the action ends at ${sh.done}`);
  }
  rollKicks.forEach((t, i) => { const [c, s] = ROLL[i % ROLL.length], [a, n] = CLIPS[c], d = (rollKicks[i + 1] ?? ROLL1) - t; if (s < a || s + d > a + n / 30 + 0.04) err.push(`roll ${i} ${c}`); });
  if (err.length) throw new Error('shot check:\n' + err.join('\n'));
}
// ---------- cameras ----------
const V = (x, y, z) => new THREE.Vector3(x, y, z);
const DZ = PORT ? 1.15 : 1.0;
function camFor(name, u, d, T) {
  const k = u / d; let pos, look = V(0, 0, 0), roll = 0;
  switch (name) {
    case 'reveal': pos = V(lerp(2.6, 0.7, eOut(k)), lerp(-1.6, 0.15, eOut(k)), lerp(2.2, 3.4, eOut(k))); break;
    case 'low': pos = V(lerp(1.3, 0.4, k), -2.0, 2.6); look = V(0, 0.35, 0); break;
    case 'low2': pos = V(lerp(-1.4, -0.3, k), -1.9, 2.5); look = V(0, 0.3, 0); roll = -0.08; break;
    case 'dutch': pos = V(lerp(-1.0, -0.6, k), 0.35, lerp(1.7, 1.45, k)); look = V(0.1, 0.25, 0); roll = 0.28; break;
    case 'dutch2': pos = V(lerp(1.0, 0.6, k), -0.3, 1.6); look = V(-0.05, -0.2, 0); roll = -0.3; break;
    case 'spin': pos = V(0, 0, lerp(2.4, 3.6, eOut(k * 1.4))); break;
    case 'orbitFast': { const a = -0.9 + k * 1.8; pos = V(Math.sin(a) * 3.2, 0.4 - k * 0.6, Math.cos(a) * 3.2); break; }
    case 'macro': pos = V(lerp(0.55, 0.25, k), lerp(1.05, -1.0, ease(k)), lerp(0.75, 0.95, k)); look = V(0, lerp(0.75, -0.75, ease(k)), 0); roll = 0.12; break;
    case 'top': pos = V(Math.sin(k * 0.8) * 0.6, lerp(3.2, 1.2, eOut(k)), lerp(1.6, 3.0, eOut(k))); look = V(0, 0, 0); break;
    case 'notif': pos = V(lerp(1.1, 0.35, eOut(k)), lerp(1.2, 0.75, k), lerp(2.4, 1.9, eOut(k))); look = V(0, 0.6, 0); roll = 0.12; break;
    case 'dock': pos = V(lerp(-1.0, -0.35, eOut(k)), lerp(-1.5, -0.9, k), lerp(2.0, 2.4, k)); look = V(0.05, -0.45, 0); roll = -0.14; break;
    case 'hero': pos = V(lerp(0.8, 0, eOut(k)), lerp(-0.4, 0, eOut(k)), lerp(4.2, 4.6, k)); break;
    case 'wallPull': pos = V(0, 0, lerp(1.6, 9, eOut(k))); look = V(0, 0, 0); break;
    case 'wallFly': pos = V(lerp(-6, 6, k), 0.5, 3.2); look = V(lerp(-4, 4, k), 0, 0); roll = 0.12; break;
    case 'wallSpin': pos = V(Math.sin(k * 1.6) * 7.5, lerp(3, -1, k), Math.cos(k * 1.6) * 7.5); look = V(0, 0, 0); roll = lerp(-0.2, 0.2, k); break;
    default: pos = V(0, 0, 3.4);
  }
  pos.sub(look).multiplyScalar(DZ).add(look);
  return { pos, look, roll };
}

// ---------- frame ----------
function hideAll() { phone.visible = grid.visible = ring.visible = false; for (const k in words) words[k].visible = false; }
window.DUR = DUR; window.FRAMES = Math.round(DUR * FPS);
const inAny = (list, T) => list.some(([a, b]) => T >= a && T < b);

window.renderFrame = async function (f) {
  const T = f / FPS, sh = shots.findLast(s => s.t <= T), u = T - sh.t, d = sh.t1 - sh.t;
  const kick = env(kicks, T, 0.11), snare = env(snares, T, 0.07), low = band('low', T), hi = band('high', T);
  const cutPunch = Math.exp(-u / 0.06);
  hideAll();
  let flat = false, rgb = 0.15 + kick * 0.9 + snare * 0.4 + cutPunch * 1.5, flash = 0, inv = 0, black = 0, slice = snare > 0.6 ? 0.6 : 0, shake = kick * 0.05;
  const flashCol = fin.uniforms.uFlashCol.value.set(1, 1, 1);
  const dropK = T >= DROP ? Math.exp(-(T - DROP) / 0.35) : 0;
  bloom.strength = 0.75 + kick * 0.5 + dropK * 1.5;

  // background layers: fast before the break, crawling through it, flat out after the slam
  const speed = T < BREAK0 ? 5 : T < DROP ? lerp(2, 0.2, (T - BREAK0) / (DROP - BREAK0)) : 16;
  tunnel.position.z = ((T * speed + kick * 0.4) % (TUN_L / 4)) + 4; tunnel.rotation.z = T * 0.1;
  tunnel.material.uniforms.uOpacity.value = (T < BREAK0 ? 0.3 : T < DROP ? 0.08 : 0.5) + low * 0.25;
  floor.position.z = (T * speed * 0.5) % 0.35; floor.material.uniforms.uOpacity.value = (T > BREAK0 && T < DROP ? 0.1 : 0.25) + kick * 0.4;
  dust.rotation.y = T * 0.03; dust.material.uniforms.uOpacity.value = 0.5;
  tunnel.visible = floor.visible = dust.visible = true;

  phone.rotation.set(0, 0, 0); phone.position.set(0, 0, 0); phone.scale.setScalar(1);
  let cam = { pos: V(0, 0, 3.4), look: V(0, 0, 0), roll: 0 };
  const setScreen = (p, clip, c, bright = 1 + kick * 0.25) => { p.userData.screen.material.map = need(clip, c); p.userData.screen.material.color.setScalar(bright * (clip === '19_lock' ? 0.55 : 1)); };
  const flatShot = (clip, c, zoom, pan, k) => {
    flat = true; flatMat.uniforms.tex.value = need(clip, c);
    const zz = lerp(zoom[0], zoom[1], eOut(k)), mx = 0.5 - 0.5 / Math.max(1, zz); // never pan off the footage
    flatMat.uniforms.uZoom.value = zz * (1 + kick * 0.04 + cutPunch * 0.08);
    flatMat.uniforms.uPan.value.set(clamp(pan[0] * eOut(k), -mx, mx), clamp(pan[1] * eOut(k), -mx, mx));
    flatMat.uniforms.uKick.value = kick; flash = Math.max(flash, cutPunch * 0.35);
  };

  if (sh.kind === 'A') {
    flatShot(sh.clip, clipT(sh, T), sh.zoom || [1, 1], sh.pan || [0, 0], u / d);
    if (sh.fade) black = ease((T - sh.fade[0]) / (sh.fade[1] - sh.fade[0]));
    if (sh.drop) { // the slam: orange-white flash, slices, a hard zoom punch
      flash = Math.exp(-u / 0.12); flashCol.copy(ORANGE).lerp(WHITE, Math.exp(-u / 0.05)); slice = Math.exp(-u / 0.25); rgb += 2.5 * Math.exp(-u / 0.2);
      flatMat.uniforms.uZoom.value *= 1 + 0.25 * Math.exp(-u / 0.15);
    }
  } else if (sh.kind === 'B') {
    phone.visible = true; setScreen(phone, sh.clip, clipT(sh, T));
    phone.rotation.y = noise(T * 0.1, 1) * 0.25 + Math.sin(T * 0.7) * 0.12; phone.rotation.x = noise(T * 0.1, 2) * 0.12;
    cam = camFor(sh.cam, u, d, T);
  } else if (sh.kind === 'R') { // 808 roll: a new screen on every kick, flat and 3D in turn
    let i = 0; for (let j = 0; j < rollKicks.length; j++) if (rollKicks[j] <= T) i = j;
    const ru = T - rollKicks[i], [clip, c0] = ROLL[i % ROLL.length], c = c0 + ru, hit = Math.exp(-ru / 0.05);
    if (i % 2 === 0) flatShot(clip, c, [1.45, 1.2], [0, 0], ru / 0.2);
    else {
      phone.visible = true; setScreen(phone, clip, c, 0.95 + hit * 0.3);
      const a = (hash(i * 3.1) - 0.5) * 1.8, r = lerp(2.3, 2.9, eOut(ru / 0.3));
      cam = { pos: V(Math.sin(a) * r, (hash(i + 3.3) - 0.5) * 1.6, Math.cos(a) * r), look: V(0, 0, 0), roll: (hash(i + 5.7) - 0.5) * 0.7 };
      phone.rotation.y = (hash(i + 8.1) - 0.5) * 0.6 + ru * 0.8;
    }
    flash = Math.max(flash, hit * 0.45); flashCol.copy(i % 3 === 0 ? ORANGE : WHITE); rgb += hit * 1.0; slice = Math.max(slice, hit * 0.5); shake = 0.08 * hit;
    if (i === 0) { ring.visible = !flat; } // (flat shots carry no ring)
  } else if (sh.kind === 'C') {
    grid.visible = true; const cols = 5, gx = 1.35, gy = 2.6;
    for (const p of grid.children) {
      const i = p.userData.i, cx = i % cols - 2, cy = Math.floor(i / cols) - 2, [a, n] = CLIPS[p.userData.clip];
      p.position.set(cx * gx, cy * gy, -Math.abs(cx) * 0.4 - Math.abs(cy) * 0.3 + Math.sin(T * 2 + i) * 0.1);
      p.rotation.set(0, cx * -0.12 + Math.sin(T * 3 + i * 0.7) * 0.4, 0);
      p.userData.screen.material.map = need(p.userData.clip, a + n / 60 + u);
      p.userData.screen.material.color.setScalar(i === 12 ? 1.2 + kick * 0.4 : 0.55 + kick * 0.5 * hash(i + Math.floor(T * 4)));
    }
    cam = camFor(sh.cam, u, d, T);
  } else if (sh.kind === 'D') {
    const w = word(sh.word, PORT ? 2.1 : 3.5); bloom.strength = 0.45 + kick * 0.3; w.visible = true; w.position.set(0, 0, 0);
    w.material.uniforms.uAssemble.value = eOut(u / 0.25) * 1.5; w.material.uniforms.uScatter.value = eIn((u - d + 0.15) / 0.15) * 0.6;
    w.material.uniforms.uColA.value.copy(WHITE); w.material.uniforms.uColB.value.copy(ORANGE);
    phone.visible = true; setScreen(phone, sh.clip, sh.c, 0.5); phone.position.set(PORT ? 0 : 3.2, PORT ? -2.6 : -0.4, -7); phone.rotation.set(0.2, T * 2.5, -0.3);
    cam = { pos: V(noise(T, 3) * 0.2, noise(T, 4) * 0.2, lerp(4.6, 4.0, u / d) * (PORT ? 1.25 : 1)), look: V(0, 0, 0), roll: lerp(-0.05, 0.05, u / d) };
    inv = u < 0.05 ? 1 : 0; rgb = rgb * 0.6 + 0.1;
  } else if (sh.kind === 'E') { // the break: bass gone, the stopwatch starts, MAINLINE LINUX builds out of dots
    const k = u / d; phone.visible = true; setScreen(phone, sh.clip, clipT(sh, T), 1);
    phone.rotation.y = lerp(0.7, PORT ? 0 : 0.18, eOut(k)); phone.rotation.x = lerp(-0.25, 0.0, eOut(k));
    phone.position.set(PORT ? 0 : -1.15, PORT ? -0.55 : 0, lerp(-1, 0, eOut(k)));
    cam = { pos: V(0, 0, lerp(5.2, 4.3, ease(k)) * (PORT ? 1.2 : 1)), look: V(0, PORT ? 0.1 : 0, 0), roll: 0 };
    const w1 = word('MAINLINE', PORT ? 2.0 : 1.8), w2 = word('LINUX', PORT ? 1.3 : 1.2);
    for (const [w, x, y, del] of [[w1, PORT ? 0 : 0.95, PORT ? 1.75 : 0.3, 0], [w2, PORT ? 0 : 0.65, PORT ? 1.25 : -0.22, 0.25]]) {
      w.visible = true; w.position.set(x, y, 0.2);
      w.material.uniforms.uAssemble.value = clamp((k - del) * 1.6) * 1.5; w.material.uniforms.uScatter.value = eIn((k - 0.9) / 0.1) * 0.4;
      w.material.uniforms.uColA.value.copy(ORANGE); w.material.uniforms.uColB.value.copy(WHITE);
    }
    rgb = 0.1 + hi * 0.5; bloom.strength = 0.6 + k * 0.4; shake = 0; slice = 0;
  } else if (sh.kind === 'F') { // outro: hero turn, words, then the phone locks on the last snare
    const k = u / d, LOCK = bar(12); phone.visible = true; setScreen(phone, sh.clip, clipT(sh, T));
    phone.rotation.y = lerp(Math.PI, 0, eOut(u / 1.4)); phone.position.y = PORT ? -0.25 : 0; phone.scale.setScalar(PORT ? 0.95 : 1); phone.position.x = PORT ? 0 : -1.15;
    cam = camFor('hero', u, d, T);
    const w1 = word('DENIAL', PORT ? 2.0 : 2.1), w2 = word('ON CMF PHONE 1', PORT ? 1.9 : 2.1);
    for (const [w, y, x, del] of [[w1, PORT ? 1.75 : 0.3, PORT ? 0 : 1.05, 0.6], [w2, PORT ? -1.68 : -0.2, PORT ? 0 : 1.05, 1.2]]) {
      w.visible = true; w.position.set(x, y, -0.4); w.material.uniforms.uAssemble.value = clamp((u - del) / 0.9) * 1.5;
      w.material.uniforms.uScatter.value = T > END - 0.5 ? eOut((T - (END - 0.5)) / 0.5) * 0.8 : 0;
      w.material.uniforms.uColA.value.copy(WHITE); w.material.uniforms.uColB.value.copy(ORANGE);
    }
    if (T >= LOCK) { const lu = T - LOCK; flash = Math.exp(-lu / 0.08) * 0.8; flashCol.copy(ORANGE); rgb += Math.exp(-lu / 0.15) * 2; shake = 0.15 * Math.exp(-lu / 0.25); }
  }

  if (inAny(STUTTER, T)) { slice = 1; rgb += 1.5; } // the track stutters: the picture freezes and tears
  // camera + shake
  camera.position.copy(cam.pos).add(V(noise(T * 3, 7), noise(T * 3, 8), 0).multiplyScalar(shake));
  camera.up.set(Math.sin(cam.roll + noise(T * 2, 9) * shake), Math.cos(cam.roll), 0); camera.lookAt(cam.look);
  camera.fov = (PORT ? 44 : 30) * (1 - kick * 0.015); camera.updateProjectionMatrix();
  rim.intensity = 30 + kick * 60; rim2.intensity = 15 + snare * 40;
  if (T < 0.033) black = 1; else if (T < 0.2) flash = Math.max(flash, Math.exp(-(T - 0.033) / 0.06)); // in on the first hit
  if (T >= DROP - 0.124 && T < DROP) black = 1; // inhale before the slam
  if (T >= END) black = 1;                     // hard cut on the last kick

  fin.uniforms.uRgb.value = rgb; fin.uniforms.uFlash.value = flash; fin.uniforms.uInv.value = inv; fin.uniforms.uSeed.value = f * 0.37;
  fin.uniforms.uBlack.value = black; fin.uniforms.uSlice.value = slice;
  rp.scene = flat ? flatScene : scene; rp.camera = flat ? flatCam : camera;
  if (flat) bloom.strength = (flatMat.uniforms.tex.value === tex['19_lock'] ? 0.12 : 0.3) + kick * 0.25 + (sh.drop ? dropK : 0);
  await loadWanted();
  composer.render();
};
window.ready = true;
