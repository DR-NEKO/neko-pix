"""Synthetic 1280x800 X11 desktop. Run only on a private test DISPLAY.
OCR x=270 y=87 w=400 h=83. Scroll x=265 y=409 w=926 h=322.
"""
import ctypes as c
import math
import os
from functools import lru_cache

P, I, U, D, S = c.c_void_p, c.c_int, c.c_ulong, c.c_double, c.c_char_p
X, C, T = (c.CDLL(lib) for lib in ("libX11.so.6", "libcairo.so.2", "libpangocairo-1.0.so.0"))


def fn(lib, name, result, *types):
    f = getattr(lib, name)
    f.argtypes, f.restype = types, result
    return f


d = fn(X, "XOpenDisplay", P, S)(None)
if not d or c.sizeof(U) != 8:
    raise SystemExit("A private 64-bit X11 test session is required")
screen = fn(X, "XDefaultScreen", I, P)(d)
root = fn(X, "XDefaultRootWindow", U, P)(d)
visual = fn(X, "XDefaultVisual", P, P, I)(d, screen)
depth = fn(X, "XDefaultDepth", I, P, I)(d, screen)
w = fn(X, "XCreateSimpleWindow", U, P, U, I, I, I, I, I, U, U)(d, root, 0, 0, 1280, 800, 0, 0, 0)
fn(X, "XStoreName", I, P, U, S)(d, w, b"Fieldnote - synthetic desktop")
if os.getenv("suite","").startswith("gnome"):
    hint=(S*2)(b"fieldnote",b"Fieldnote")
    fn(X,"XSetClassHint",I,P,U,P)(d,w,hint)
motif = fn(X, "XInternAtom", U, P, S, I)(d, b"_MOTIF_WM_HINTS", 0)
fn(X, "XChangeProperty", I, P, U, U, U, I, I, P, I)(d,w,motif,motif,32,0,(U*5)(2,0,0,0,0),5)
fn(X, "XSelectInput", I, P, U, c.c_long)(d, w, 1 << 2)  # ButtonPressMask
pix = fn(X, "XCreatePixmap", U, P, U, I, I, I)(d, w, 1280, 800, depth)
surface = fn(C, "cairo_xlib_surface_create", P, P, U, P, I, I)(d, pix, visual, 1280, 800)
g = fn(C, "cairo_create", P, P)(surface)
layout = fn(T, "pango_cairo_create_layout", P, P)(g)
font = lru_cache(None)(fn(T, "pango_font_description_from_string", P, S))
set_font = fn(T, "pango_layout_set_font_description", None, P, P)
set_text = fn(T, "pango_layout_set_text", None, P, S, I)
show = fn(T, "pango_cairo_show_layout", None, P, P)
move = fn(C, "cairo_move_to", None, P, D, D)
arc = fn(C, "cairo_arc", None, P, D, D, D, D, D)
source = fn(C, "cairo_set_source_rgb", None, P, D, D, D)
ink, muted, mint, white = "142e42", "627988", "047e74", "ffffff"
palette = [mint, "5864cb", "dd7742", "2584bb"]


def rect(x, y, width, height, color, radius=0):
    source(g, *(v / 255 for v in bytes.fromhex(color)))
    if radius:
        r = radius
        for i, (u, v) in enumerate([(width-r, r), (width-r, height-r), (r, height-r), (r, r)]):
            arc(g, x+u, y+v, r, (i-1)*math.pi/2, i*math.pi/2)
    else:
        fn(C, "cairo_rectangle", None, P, D, D, D, D)(g, x, y, width, height)
    fn(C, "cairo_fill", None, P)(g)


def label(x, y, text, size=15, color=ink, face="DejaVu Sans"):
    set_font(layout, font(f"{face} {size}px".encode()))
    set_text(layout, text.encode(), -1)
    move(g, x, y)
    source(g, *(v / 255 for v in bytes.fromhex(color)))
    show(g, layout)
    C.cairo_new_path(P(g))


if os.getenv("NPIX_SYNTHETIC_LIVE"):
    # A real X11 client whose content changes even while fully obscured.
    import time
    from pathlib import Path
    signal = Path(os.environ["NPIX_SYNTHETIC_LIVE"])
    fn(X, "XStoreName", I, P, U, S)(d,w,b"North Station / Orin NX")
    fn(X, "XMoveResizeWindow", I,P,U,I,I,I,I)(d,w,86,140,578,368)
    fn(X, "XMapWindow",I,P,U)(d,w)
    prev=None
    while True:
        idx=(signal.read_text().strip() or "0") if signal.exists() else "0"
        if idx != prev:
            prev=idx
            n=int(idx)
            color=["126958","b64346","435ad6","7739b2"][n]
            rect(0,0,1280,800,"e4edf4")
            label(20,12,"NORTH    /    Orin NX     ·     01",16,ink,"DejaVu Sans Bold")
            rect(0,47,478,231,"102639")
            rect(13,56,26,26,color,6)
            label(48,60,"实时负载    /    GPU",14,"d0e6ee")
            label(379,58,"样本  0"+str(n+1),13,"accbd9")
            label(17,93,str([42,94,68,87][n])+"%",34,white,"DejaVu Sans Bold")
            for j in range(4):
                rect(18,155+29*j,442,1,"284055")
            for j in range(55):
                h=int(50+14*n+19*math.sin(0.29*j+1.2*n)+14*math.sin(.063*j*j+n))
                rect(20+8*j,254-h,5,h,["5fe4b9","ff8c87","8aabfb","cda0fc"][n],2)
            label(19,300,"监测示例   ·   模拟数据",15,muted)
            C.cairo_surface_flush(P(surface))
            fn(X, "XSetWindowBackgroundPixmap", I, P, U, U)(d, w, pix)
            fn(X, "XClearWindow", I, P, U)(d, w)
            fn(X, "XFlush", I, P)(d)
            print(n,flush=True)
        time.sleep(.04)


def draw(first):
    rect(0, 0, 1280, 800, "d6e4e9")
    if not os.getenv("suite","").startswith("gnome"):
        rect(0, 0, 1280, 32, "17232f")
        for x, title in [(22, "活动     Fieldnote"), (560, "12月29日   14:32"), (1120, "中     Wi-Fi    100%")]:
            label(x, 7, title, 13, white)
    rect(30, 57, 1220, 722, "b1c8d1", 18)
    rect(30, 53, 1220, 722, ink, 18)
    rect(227, 53, 1023, 722, "f3f7fa", 18)
    rect(227, 53, 22, 722, "f3f7fa")
    for i, h in enumerate([14, 28, 20]):
        rect(54+i*9, 100-h/2, 6, h, "58ddbf", 3)
    label(90, 86, "Fieldnote", 20, white, "DejaVu Sans Bold")
    label(56, 165, "WORKSPACE", 12, "8ca7b8")
    rect(45, 197, 167, 44, "255161", 9)
    for i, title in enumerate(["运行概览", "设备列表", "性能分析", "实验记录", "报告归档"]):
        label(59, 209+i*53, f"0{i+1}    {title}", 16, "69efd0" if not i else "c3d5df")
    label(56, 700, "LAB  /  07", 13, "82abc0")
    label(56, 724, "本地工作区", 16, white)
    label(273, 92, "Edge Station 2048", 31, ink, "DejaVu Sans Bold")
    label(275, 137, "设备性能概览", 19, muted)
    rect(1073, 104, 127, 37, "d4f2e9", 17)
    rect(1092, 118, 9, 9, mint, 4.5)
    label(1112, 112, "设备在线", 15, mint)
    for i, (title, value) in enumerate([("处理帧率", "42.8 fps"), ("推理耗时", "23.4 ms"), ("核心温度", "53.7 °C")]):
        x = 263+i*319
        rect(x, 190, 301, 112, white, 13)
        label(x+19, 209, title, 16, muted)
        label(x+19, 245, value, 25, ink, "DejaVu Sans Bold")
        for j in range(16):
            h = 21+10*math.sin(i*7+j*.63)+(j*17+i*11) % 21
            rect(x+164+j*7.4, 272-h, 5, h, palette[i], 2)
    rect(263, 326, 939, 422, white, 13)
    label(282, 343, "推理任务记录", 19)
    label(1085, 345, f"{first+1:02} – {first+7:02} / 63", 14, muted)
    rect(264, 376, 937, 33, "e9f0f5")
    for x, title in [(287, "任务编号"), (464, "采集场景"), (679, "时间"), (883, "帧率"), (1030, "性能分布")]:
        label(x, 383, title, 14, muted)
    for i in range(7):
        n, y = first+i, 409+i*46
        k = (n*619 + n*n*31 + 743) % 10007
        scene = ["林间步道", "河岸湿地", "滨海公路", "城市广场", "雪山营地", "码头仓库"][n % 6]
        label(286, y+13, f"NX-{2048+n:04} / {k:04}", 15, ink, "DejaVu Sans Mono")
        label(464, y+12, f"{scene}   {chr(65+n%26)}-{k%99:02}")
        label(679, y+13, f"14:{32-n//2:02}:{58-n%2*30:02}.{k%1000:03}", 15, muted)
        label(883, y+13, f"{25+k/353:.2f}", 15, palette[k%4], "DejaVu Sans Bold")
        for j in range(21):
            h = 4 + (k*(j+3)+j*j*5) % 23
            rect(1030+6*j, y+35-h, 4, h, palette[(k+j//8)%4], 2)
        rect(282, y+45, 886, 1, "e3ecf0")
    rect(1193, 409+first*5, 4, 42, "a4b8c3", 2)
    if os.getenv("suite") == "scrollx":
        rect(265,409,924,322,"f9fbfc")
        for j in range(7):
            x = 265+j*132
            n = column+j
            k = (n*937 + n*n*313 + 97) % 10007
            rect(x+6,421,117,295,white,7)
            label(x+16,438, f"2026 / {n+1:02}", 15, muted)
            label(x+16,470, f"{k+250:05}", 20, palette[k%4],"DejaVu Sans Bold")
            for i in range(14):
                h = 10 + (k*(i+3)+i*i*5) % 84
                rect(x+15+7*i,612-h,4,h,palette[(k+i//6)%4],2)
            label(x+16,645,f"NX-{k%4096:04}",15,ink,"DejaVu Sans Mono")
            label(x+16,674,f"{(k+22)/157:.2f} ms",14,muted)
    if os.getenv("suite") == "redact":
        rect(263,87,932,541,white,15)
        rect(308,127,56,56,"047e74",16)
        rect(320,139,32,32,"7bddb5",15)
        label(391,135,"Name: Hazel",27,ink)
        label(311,220,"demo@example.org",28,ink)
        label(754,220,"demo@example.org",28,ink)
        label(311,288,"13812345678",28,ink)
        label(754,288,"192.168.1.100",28,ink)
        label(311,363,"https://example.org/demo",28,ink)
        label(311,435,"Project notes",28,ink)
        label(311,530,"Review before sharing.",19,muted)
    if os.getenv("suite") == "languages":
        rect(248, 88, 935, 268, white, 12)
        label(268, 103, "日本語の文字認識", 41, "131313", "Noto Sans CJK JP")
        label(268, 185, "한국어 문자 인식", 41, "131313", "Noto Sans CJK KR")
        label(268, 267, "繁體中文測試", 41, "131313", "Noto Sans CJK TC")
    C.cairo_surface_flush(P(surface))
    fn(X, "XSetWindowBackgroundPixmap", I, P, U, U)(d, w, pix)
    fn(X, "XClearWindow", I, P, U)(d, w)
    fn(X, "XFlush", I, P)(d)


if os.getenv("suite")=="ocr":
    # Original, offscreen test document with baselines crossing OCR tile cuts.
    old=g,layout
    sheet=fn(C,"cairo_image_surface_create",P,I,I,I)(0,550,7230)
    g=fn(C,"cairo_create",P,P)(sheet)
    layout=fn(T,"pango_cairo_create_layout",P,P)(g)
    rect(0,0,550,7230,white)
    for row,cy in enumerate([90,1510,3200,4490,5510,6400,7020]):
        label(42,cy-24,f"Sample  {row+10}",40,"111111","DejaVu Sans")
    assert fn(C,"cairo_surface_write_to_png",I,P,S)(sheet,os.fsencode(os.path.join(os.environ["results"],"tall.png")))==0
    g,layout=old

column = 0
first = 0
draw(first)
if os.getenv("suite") in ("guard","windows","candidate-edge","editor-fast","gnome-editor-fast","candidate-window","gnome-candidate-window","gnome-candidate-files"):
    # A visible, unmanaged popup, with unchanged focus and pointer child.
    # OverrideRedirect's native offset in LP64 XSetWindowAttributes.
    class Attributes(c.Structure):
        _fields_ = [(s,U) for s in ("background","bg","border","border_pixel")] + [
            ("bit",I), ("gravity",I), ("backing",I), ("planes",U), ("pixel",U),
            ("save",I), ("mask",U), ("dnp",U), ("override",I), ("colormap",U), ("cursor",U)]
    places = [(23,59,"Aside"),(976,590,"Cover")] if os.getenv("suite")=="guard" else [
        (312,201,"Aside"),(805,201,"Cover")]
    for x,y,name in places:
        extra = fn(X, "XCreateSimpleWindow", U, P, U, I, I, I, I, I, U, U)(d, root, x, y, 151, 85, 0, 0, 0x2479a0)
        attrs=Attributes()
        attrs.override=1
        fn(X,"XChangeWindowAttributes",I,P,U,U,P)(d,extra,1<<9,c.byref(attrs))
        fn(X,"XStoreName",I,P,U,S)(d,extra,name.encode())
        print(name,extra,flush=True)
    if os.getenv("suite","").endswith(("candidate-window","candidate-files")):
        # A compositor or system utility can own a screen-sized window
        # with only a tiny visible island and no pointer input.
        helper = X.XCreateSimpleWindow(d, root, 0, 0, 1280, 800, 0, 0, 0x237bdc)
        X.XChangeWindowAttributes(d,helper,1<<9,c.byref(attrs))
        shape = fn(c.CDLL("libXext.so.6"),"XShapeCombineRectangles",None,P,U,I,I,I,P,I,I,I)
        area = (c.c_short*4)(1050,55,60,20)
        shape(d,helper,0,0,0,area,1,0,0)
        shape(d,helper,2,0,0,None,0,0,0)
        print("Helper",helper,flush=True)

fn(X, "XMapWindow", I, P, U)(d, w)
fn(X, "XLowerWindow", I, P, U)(d, w)
event = (I*48)()  # LP64 XEvent. XButtonEvent x, y and button at 64, 68, 84 bytes.
next_event = fn(X, "XNextEvent", I, P, P)
while True:
    next_event(d, event)
    if event[0] == 4 and event[21] in (6, 7) and os.getenv("suite") == "scrollx":
        column=max(0,min(12,column+(1 if event[21]==7 else -1)))
        print(f"wheel {event[21]} {column}",flush=True)
        if column==5:
            import time
            time.sleep(0.65)
        draw(first)
    if event[0] == 4 and event[21] in (4, 5) and 263 <= event[16] < 1202 and 376 <= event[17] < 748:
        first = max(0, min(56, first + (2 if event[21] == 5 else -2)))
        if os.getenv("suite") in ("scroll","guard","scrollx","dual","dual-change","screens"):
            print(f"wheel {event[21]} {first}",flush=True)
        draw(first)
