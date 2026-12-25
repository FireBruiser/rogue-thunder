import sys, math, collections, os, json
cipher_path, ref_path, out_path = sys.argv[1:4]
cipher = open(cipher_path,'rb').read()
ref = open(ref_path,'rb').read()
freq = collections.Counter(ref)
total = sum(freq.values())
# Smooth a byte-level language model from decoded logs; unseen bytes are heavily penalised.
logp = [math.log((freq.get(b,0)+0.05)/(total+256*0.05)) for b in range(256)]
best_key = bytearray()
sec = []
for j in range(128):
    col = cipher[j::128]
    best_k, best_score = 0, -1e300
    scores = []
    for k in range(256):
        sc = sum(logp[b ^ k] for b in col)/len(col)
        scores.append(sc)
        if sc > best_score:
            best_k, best_score = k, sc
    best_key.append(best_k)
    ordered = sorted(scores, reverse=True)
    sec.append(round(ordered[0]-ordered[1],3))
plain = bytes(b ^ best_key[i % 128] for i,b in enumerate(cipher))
open(out_path,'wb').write(plain)
print('key_hex', best_key.hex())
print('min_score_gap', min(sec), 'mean', sum(sec)/len(sec))
print('head', repr(plain[:200]))