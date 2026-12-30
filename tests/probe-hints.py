"""Inspect the decoded synthetic movie. Never access an input device."""
from sys import stdin
w, h = 346, 145
def colored(video,x,y,match):
    return sum(match(*video[k:k+3]) for j in range(y-15,y+16) for i in range(x-15,x+16)
               for k in [3*(j*w+i)])
def badge(video):
    return sum(sum(video[k:k+3])<200 for j in range(122,139) for i in range(143,203) for k in [3*(j*w+i)])
frames = []
while data := stdin.buffer.read(w*h*3):
    assert len(data)==w*h*3
    frames.append([colored(data,117,49,lambda r,g,b:g>160 and g>r+55 and b>95),
                   colored(data,175,49,lambda r,g,b:r>185 and r>g+60 and b>65),
                   colored(data,240,49,lambda r,g,b:r>195 and g>135 and r>b+70),
                   colored(data,147,65,lambda r,g,b:b>188 and b>r+55 and g>120),
                   badge(data)])
assert len(frames)>44,len(frames)
for key,values,threshold in zip(("left","right","middle","wheel","modifiers"),zip(*frames),(28,27,26,20,460)):
    indexes=[i for i,v in enumerate(values) if v>threshold]
    print(key,"peak",max(values),"frames",indexes,flush=True)
    assert len(indexes)>=2,key
    assert not set(indexes).intersection([0,len(frames)-1]),key
    if key in ("left","modifiers"):
        assert any(b-a>14 for a,b in zip(indexes,indexes[1:])),key
