import librosa, numpy as np, json, sys
A0, A1, FPS = float(sys.argv[3]), float(sys.argv[4]), 60
y, sr = librosa.load(sys.argv[1], sr=22050, mono=True, offset=A0-1, duration=A1-A0+2)
hop = 256; Sp = np.abs(librosa.stft(y, hop_length=hop)); f = librosa.fft_frequencies(sr=sr)
t = librosa.frames_to_time(np.arange(Sp.shape[1]), sr=sr, hop_length=hop) - 1.0
def band(lo, hi):
    e = Sp[(f >= lo) & (f < hi)].sum(0); return e / np.percentile(e, 98)
low, mid, high = band(20, 120), band(300, 2000), band(3000, 10000)
def onsets(lo, hi, k):
    on = librosa.onset.onset_strength(sr=sr, S=librosa.amplitude_to_db(Sp[(f >= lo) & (f < hi)]), hop_length=hop)
    pk = librosa.util.peak_pick(on, pre_max=6, post_max=6, pre_avg=20, post_avg=20, delta=on.std()*k, wait=12)
    tt = t[pk]; s = on[pk] / on[pk].max(); m = (tt >= 0) & (tt < A1-A0)
    return [[round(float(a), 3), round(float(b), 3)] for a, b in zip(tt[m], s[m])]
ft = np.arange(0, A1-A0, 1/FPS)
out = {"A0": A0, "A1": A1, "fps": FPS,
       "low": np.round(np.clip(np.interp(ft, t, low), 0, 1.5), 3).tolist(),
       "high": np.round(np.clip(np.interp(ft, t, high), 0, 1.5), 3).tolist(),
       "kicks": onsets(20, 120, 1.2), "snares": onsets(1500, 6000, 1.5)}
assert len(out["low"]) == len(ft) and out["kicks"], "empty analysis"
json.dump(out, open(sys.argv[2], "w"))
print(len(out["kicks"]), "kicks", len(out["snares"]), "snares;", "kicks:", [k[0] for k in out["kicks"]])
