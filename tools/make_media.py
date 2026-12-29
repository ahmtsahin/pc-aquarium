"""Builds every picture and clip used in the README from the program itself, and the picture shown
when the repository link is shared.

The aquarium renders the frames (with demo data, never your real programs) through its hidden
`--shot`, `--gallery`, `--icon` and `--reel` switches; this script adds the cursor, click ripples and
captions and encodes the results.

Usage:  python tools/make_media.py target/release/pc-aquarium.exe media [scene ...]
Scenes: stills social hero hover jellyfish feed startle daynight screens reel   (all of them when none is given)
Extra:  clip   (a full HD clip for sharing on social sites; made only when named)
Needs:  Python with Pillow and NumPy, and ffmpeg on the PATH.
"""
import re
import struct
import subprocess
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageDraw, ImageFont

EXE = str(Path(sys.argv[1]).resolve())
OUT = Path(sys.argv[2])
WANT = set(sys.argv[3:]) or {"stills", "social", "hero", "hover", "jellyfish", "feed", "startle", "daynight", "screens", "reel"}
OUT.mkdir(parents=True, exist_ok=True)
FPS = 30
# The background is named too: without it the pictures would show the one last chosen in the menu.
BASE = ["--demo", "--lang", "en", "--no-help", "--scene", "reef"]
FONTS = "C:/Windows/Fonts/"
# GitHub accepts videos of up to 10 MB in a README; the showreel is squeezed to fit.
REEL_BYTES = 9.3e6


def font(px, name="seguisb.ttf"):
    try:
        return ImageFont.truetype(FONTS + name, px)
    except OSError:
        return ImageFont.load_default()


def frames(scene, size, seconds, extra, warm):
    """Runs one scripted scene and yields (info, RGB array) for every frame."""
    w, h = size
    cmd = [EXE, "--reel", scene, "--size", f"{w}x{h}", "--seconds", str(seconds), "--fps", str(FPS), "--warm", str(warm)] + BASE + extra
    proc = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)

    def read(n):
        buf = bytearray()
        while len(buf) < n:
            chunk = proc.stdout.read(n - len(buf))
            if not chunk:
                return None
            buf += chunk
        return bytes(buf)

    try:
        while True:
            # 32-byte header: "REEL", frame, width, height, cursor x, cursor y, event, hour.
            head = read(32)
            if head is None:
                break
            assert head[:4] == b"REEL", head[:8]
            _, fw, fh = struct.unpack("<III", head[4:16])
            cx, cy = struct.unpack("<ff", head[16:24])
            (event,) = struct.unpack("<I", head[24:28])
            (hour,) = struct.unpack("<f", head[28:32])
            raw = read(fw * fh * 4)
            if raw is None:
                break
            rgb = np.frombuffer(raw, dtype=np.uint8).reshape(fh, fw, 4)[:, :, :3]
            yield {"cursor": (cx, cy) if cx >= 0 else None, "event": event, "hour": hour}, rgb
    finally:
        # A scene can be left before its end; the program is still drawing then.
        proc.kill()
        proc.wait()


def make_cursor(scale):
    """An anti-aliased arrow pointer (RGBA)."""
    k = 8
    pts = [(1, 1), (1, 17), (5, 13.2), (8, 20), (10.6, 18.8), (7.6, 12.2), (13, 12.2)]
    big = Image.new("RGBA", (int(16 * scale * k), int(23 * scale * k)), (0, 0, 0, 0))
    d = ImageDraw.Draw(big)
    d.polygon([(x * scale * k, y * scale * k) for x, y in pts], fill=(255, 255, 255, 255), outline=(15, 20, 30, 255), width=int(1.3 * scale * k))
    return big.resize((int(16 * scale), int(23 * scale)), Image.LANCZOS)


def pill(d, x, y, text, f, height):
    """A caption on a dark rounded strip."""
    pad = height * 0.4
    d.rounded_rectangle([x, y, x + d.textlength(text, font=f) + pad * 2, y + height], radius=height / 2, fill=(5, 18, 31, 190))
    d.text((x + pad, y + height / 2), text, font=f, fill=(242, 250, 255, 255), anchor="lm")


class Overlay:
    """Draws the pointer, click ripples and an optional caption or clock over the frames."""

    def __init__(self, size, caption=None, clock=False):
        self.scale = size[1] / 720.0
        self.cursor = make_cursor(1.9 * self.scale)
        self.clicks = []  # (frame, x, y, kind)
        self.caption = caption
        self.clock = clock

    def track(self, info, n):
        """Remembers a click; called for every frame, drawn or not."""
        if info["event"] and info["cursor"] and all(c[0] != n for c in self.clicks):
            self.clicks.append((n, info["cursor"][0], info["cursor"][1], info["event"]))

    def apply(self, info, rgb, n):
        self.track(info, n)
        img = Image.fromarray(rgb, "RGB").convert("RGBA")
        layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
        d = ImageDraw.Draw(layer)
        s = self.scale
        for at, x, y, kind in self.clicks:
            k = (n - at) / 20.0
            if 0 <= k <= 1:
                # White for the left button, amber for the right one.
                color = (255, 255, 255) if kind == 1 else (255, 170, 80)
                for j, lag in enumerate((0.0, 0.18)):
                    kk = k - lag
                    if kk > 0:
                        r = (10 + 70 * kk) * s
                        d.ellipse([x - r, y - r, x + r, y + r], outline=color + (int(230 * (1 - kk) ** 1.5),), width=max(2, int((5 - 2 * j) * s)))
        text = self.caption
        if self.clock:
            hour = info["hour"] % 24
            text = f"{int(hour):02d}:{int((hour % 1) * 60) // 10 * 10:02d}"
        if text:
            # Top left: the bottom left belongs to the program's own notices.
            pill(d, 28 * s, 26 * s, text, font(int(27 * s)), 46 * s)
        img = Image.alpha_composite(img, layer)
        # In a scene cut out of a larger frame the pointer can still be outside the picture.
        if info["cursor"] and 0 <= info["cursor"][0] < img.width and 0 <= info["cursor"][1] < img.height:
            img.alpha_composite(self.cursor, (int(info["cursor"][0]), int(info["cursor"][1])))
        return img.convert("RGB")


def fade(img, n, total, head=5, tail=7):
    """Fades a video segment in from black and out again."""
    k = min(1.0, (n + 1) / head, (total - n) / tail)
    return img if k >= 1.0 else Image.eval(img, lambda v: int(v * max(0.0, k)))


class Video:
    """Collects frames into a high-quality master file."""

    def __init__(self, path, size):
        self.path, self.size, self.count = path, size, 0
        self.proc = subprocess.Popen(
            ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{size[0]}x{size[1]}", "-r", str(FPS), "-i", "-",
             "-c:v", "libx264", "-preset", "slow", "-crf", "19", "-pix_fmt", "yuv420p", str(path)],
            stdin=subprocess.PIPE)

    def add(self, img):
        self.proc.stdin.write((img if img.size == self.size else img.resize(self.size, Image.LANCZOS)).tobytes())
        self.count += 1

    def finish(self, final):
        """Closes the master and writes a two-pass 960×540 copy that fits GitHub's size limit."""
        self.proc.stdin.close()
        self.proc.wait()
        bitrate = int(REEL_BYTES * 8 / (self.count / FPS) / 1000)
        log = str(self.path.with_suffix(""))
        common = ["ffmpeg", "-y", "-loglevel", "error", "-i", str(self.path), "-vf", "scale=960:540:flags=lanczos", "-c:v", "libx264", "-preset", "slow", "-b:v", f"{bitrate}k", "-passlogfile", log, "-an"]
        subprocess.run(common + ["-pass", "1", "-f", "null", "NUL" if sys.platform == "win32" else "/dev/null"], check=True)
        subprocess.run(common + ["-pass", "2", "-pix_fmt", "yuv420p", "-movflags", "+faststart", str(final)], check=True)
        for leftover in [self.path] + list(self.path.parent.glob(self.path.stem + "*.log*")):
            leftover.unlink(missing_ok=True)
        print(f"{final.name}: {self.count / FPS:.0f} s, {final.stat().st_size / 1e6:.2f} MB", flush=True)


def save_webp(path, images, fps, quality):
    """Writes a looping animated WebP. ffmpeg does the encoding; Pillow's own encoder is far slower.
    `libwebp` codes every frame whole. `libwebp_anim` keeps blocks that changed only a little since
    the frame before, which leaves stale squares in the smooth water without making the file smaller."""
    w, h = images[0].size
    proc = subprocess.Popen(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{w}x{h}", "-r", str(fps), "-i", "-",
         "-c:v", "libwebp", "-lossless", "0", "-q:v", str(quality), "-compression_level", "5", "-loop", "0", "-an", str(path)],
        stdin=subprocess.PIPE)
    for img in images:
        proc.stdin.write(img.tobytes())
    proc.stdin.close()
    proc.wait()
    print(f"{path.name}: {len(images)} frames, {path.stat().st_size / 1e6:.2f} MB", flush=True)


def scene(name, seconds, extra, clip_size, caption, video, warm, clock=False, size=(1280, 720), cut=None, length=None):
    """Renders a scene at 1280×720. Returns every second frame, scaled down, for the looping clip;
    all frames also go into the video, with a caption. `cut` (x, y, width, height) keeps only that
    part of a frame drawn at `size`; `length` is how long the program plays the scene when only its
    first `seconds` are wanted."""
    total = int(round(seconds * FPS))
    x0, y0, w, h = cut or (0, 0, *size)
    plain, titled = Overlay((w, h), None, clock), Overlay((w, h), caption, clock)
    keep = []
    for n, (info, rgb) in enumerate(frames(name, size, length or seconds, extra, warm)):
        if n == total:
            break
        if cut:
            rgb = np.ascontiguousarray(rgb[y0:y0 + h, x0:x0 + w])
            if info["cursor"]:
                info["cursor"] = (info["cursor"][0] - x0, info["cursor"][1] - y0)
        plain.track(info, n)
        if n % 2 == 0:
            keep.append(plain.apply(info, rgb, n).resize(clip_size, Image.LANCZOS))
        if video is not None:
            video.add(fade(titled.apply(info, rgb, n), n, total))
    return keep


def monitors(rgb, canvas, screen_w, top, gap=26, bezel=9):
    """Shows a frame that spans two screens as two monitors standing side by side."""
    h, w, _ = rgb.shape
    half = w // 2
    screen_h = screen_w * 9 // 16
    img = Image.new("RGB", canvas, (13, 17, 23))
    d = ImageDraw.Draw(img)
    x = (canvas[0] - (screen_w * 2 + gap + bezel * 4)) // 2
    # The second screen sits a few pixels lower than the first, as on the machine this was made on.
    for part in (rgb[: half * 9 // 16, :half], rgb[h - half * 9 // 16:, half:]):
        d.rounded_rectangle([x, top, x + screen_w + bezel * 2, top + screen_h + bezel * 2], radius=12, fill=(34, 39, 48))
        img.paste(Image.fromarray(np.ascontiguousarray(part), "RGB").resize((screen_w, screen_h), Image.LANCZOS), (x + bezel, top + bezel))
        foot = top + screen_h + bezel * 2
        cx = x + bezel + screen_w // 2
        d.rectangle([cx - 26, foot, cx + 26, foot + 26], fill=(34, 39, 48))
        d.rounded_rectangle([cx - 90, foot + 24, cx + 90, foot + 34], radius=5, fill=(34, 39, 48))
        x += screen_w + bezel * 2 + gap
    return img


def shot(path, size, extra, warm):
    """One still frame, saved as a JPEG."""
    tmp = OUT / "_shot.png"
    subprocess.run([EXE, "--shot", str(tmp), "--size", f"{size[0]}x{size[1]}", "--warm", str(warm)] + BASE + extra, stderr=subprocess.DEVNULL, check=True)
    img = Image.open(tmp).convert("RGB")
    tmp.unlink()
    img.save(path, quality=90, optimize=True, progressive=True)
    print(f"{path.name}: {img.size[0]}x{img.size[1]}, {path.stat().st_size / 1e6:.2f} MB", flush=True)


# ------------------------------------------------------------------------------------- stills
if "stills" in WANT:
    full = (1920, 1080)
    shot(OUT / "day.jpg", full, ["--hour", "11", "--labels", "big"], warm=52)
    shot(OUT / "sunset.jpg", full, ["--hour", "18.9", "--labels", "off", "--no-panel"], warm=70)
    shot(OUT / "night.jpg", full, ["--hour", "23.5", "--labels", "off", "--no-panel"], warm=88)
    shot(OUT / "morning.jpg", full, ["--hour", "7.1", "--labels", "off", "--no-panel"], warm=34)
    # After 119.5 simulated seconds the browser whale is in the clear, so the card is its own, and it
    # opens beside the panel instead of over it.
    shot(OUT / "card.jpg", full, ["--hour", "11", "--labels", "off", "--hover", "chrome", "--ui-scale", "1.5"], warm=119.5)
    shot(OUT / "two-screens.jpg", (3840, 1084), ["--hour", "11", "--labels", "big", "--hud-area", "0,0,1920,1080"], warm=70)
    subprocess.run([EXE, "--icon", str(OUT / "icon.png"), "--size", "256x256"], check=True)

    # The four other backgrounds in one picture, each with its name.
    grid = Image.new("RGB", (1920, 1080))
    for i, (key, title, warm) in enumerate([("kelp", "Kelp forest", 78), ("wreck", "Shipwreck", 62), ("temple", "Sunken temple", 78), ("deep", "Deep sea", 46)]):
        tmp = OUT / "_place.png"
        # The last `--scene` counts: this one replaces the reef named in BASE.
        args = ["--scene", key, "--hour", "11", "--labels", "off", "--no-panel"]
        subprocess.run([EXE, "--shot", str(tmp), "--size", "1920x1080", "--warm", str(warm)] + BASE + args, stderr=subprocess.DEVNULL, check=True)
        cell = Image.open(tmp).convert("RGB").resize((960, 540), Image.LANCZOS)
        tmp.unlink()
        pill(ImageDraw.Draw(cell, "RGBA"), 20, 474, title, font(27), 46)
        grid.paste(cell, ((i % 2) * 960, (i // 2) * 540))
    grid.save(OUT / "backgrounds.jpg", quality=90, optimize=True, progressive=True)
    print(f"backgrounds.jpg: {(OUT / 'backgrounds.jpg').stat().st_size / 1e6:.2f} MB", flush=True)

    # The system panel in every language, cut out of full frames and laid out in a grid.
    cells = []
    for code in ["en", "tr", "de", "fr", "es", "it", "pt", "ru"]:
        tmp = OUT / "_lang.png"
        args = ["--shot", str(tmp), "--size", "1920x1080", "--warm", "52", "--demo", "--no-help", "--scene", "reef", "--lang", code, "--hour", "11", "--labels", "off", "--ui-scale", "2"]
        subprocess.run([EXE] + args, stderr=subprocess.DEVNULL, check=True)
        cells.append(Image.open(tmp).convert("RGB").crop((1920 - 760, 0, 1920, 540)))
        tmp.unlink()
    grid = Image.new("RGB", (760 * 4, 540 * 2))
    for i, cell in enumerate(cells):
        grid.paste(cell, ((i % 4) * 760, (i // 4) * 540))
    grid = grid.resize((1900, 675), Image.LANCZOS)
    grid.save(OUT / "languages.jpg", quality=90, optimize=True, progressive=True)
    print(f"languages.jpg: {(OUT / 'languages.jpg').stat().st_size / 1e6:.2f} MB", flush=True)

    # The species chart: the program's own gallery frame with a name tag under each fish.
    tmp = OUT / "_gallery.png"
    subprocess.run([EXE, "--gallery", str(tmp), "--size", "1920x1080", "--lang", "en"], stderr=subprocess.DEVNULL, check=True)
    img = Image.open(tmp).convert("RGBA")
    tmp.unlink()
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    names = [
        ("Sardine school", "svchost & small helpers"), ("Sea bream", "office & file tools"), ("Clownfish", "chat & mail"), ("Blue tang", "music, video, games"),
        ("Yellow tang", "music, video, games"), ("Moorish idol", "music, video, games"), ("Bonito", "developer tools"), ("Grouper", "Windows core"),
        ("Shark", "antivirus & security"), ("Humpback whale", "browsers & anything over 2 GB"), ("Manta ray", "graphics & GPU"), ("Sea turtle", "KDE Plasma desktop"),
    ]
    spots = [(270, 300), (690, 320), (1215, 330), (1650, 320), (265, 668), (700, 712), (1195, 622), (1610, 648), (300, 950), (735, 992), (1215, 992), (1700, 992)]
    big, small = font(30), font(23, "segoeui.ttf")
    for (title, what), (x, y) in zip(names, spots):
        w = max(d.textlength(title, font=big), d.textlength(what, font=small)) + 36
        d.rounded_rectangle([x - w / 2, y - 6, x + w / 2, y + 74], radius=16, fill=(5, 18, 31, 178))
        d.text((x, y + 16), title, font=big, fill=(242, 250, 255, 255), anchor="mm")
        d.text((x, y + 51), what, font=small, fill=(169, 201, 220, 255), anchor="mm")
    Image.alpha_composite(img, layer).convert("RGB").save(OUT / "species.jpg", quality=90, optimize=True, progressive=True)
    print(f"species.jpg: {(OUT / 'species.jpg').stat().st_size / 1e6:.2f} MB", flush=True)

# ------------------------------------------------------------------------------ social preview
if "social" in WANT:
    # The picture GitHub shows when the repository link is shared (Settings > Social preview): 1280×640
    # and under 1 MB. One frame is rendered three times larger and halved, which smooths the water, then
    # cut down to the browser whale and its info card. The pointer and the title are added here.
    W, H, ZOOM = 1280, 640, 1.5
    tmp = OUT / "_social.png"
    args = ["--shot", str(tmp), "--size", f"{int(W * ZOOM * 2)}x{int(H * ZOOM * 2)}", "--warm", "84", "--hour", "10.5", "--labels", "off", "--no-panel", "--hover", "chrome", "--ui-scale", "2.7", "--list"]
    said = subprocess.run([EXE] + args + BASE, capture_output=True, text=True, encoding="utf-8", errors="replace", check=True).stderr
    # `--list` ends each fish's line with where it is on screen: that is where the pointer rests.
    at = re.search(r"(?m)^chrome\s.*?(\d+),(\d+)\s*$", said)
    px, py = (int(at.group(1)) / 2, int(at.group(2)) / 2) if at else (W * ZOOM / 2, H * ZOOM / 3)
    if "under the cursor: chrome" not in said:
        print("social-preview.jpg: another fish is under the pointer, so the card is not the browser's; change --warm", flush=True)
    img = Image.open(tmp).convert("RGB")
    tmp.unlink()
    img = img.resize((img.width // 2, img.height // 2), Image.LANCZOS)
    # The pointer sits just right of the middle near the top: the card opens below it, on the right.
    x0 = int(min(max(px - 650, 0), img.width - W))
    y0 = int(min(max(py - 117, 0), img.height - H))
    img = img.crop((x0, y0, x0 + W, y0 + H)).convert("RGBA")
    # The title sits on a plate in the style of the program's own cards.
    words, title, small = "Every program running on your PC is a fish.", font(70, "segoeuib.ttf"), font(31)
    x, y, h = 48, H - 200, 160
    side = h - 40
    layer = Image.new("RGBA", img.size, (0, 0, 0, 0))
    d = ImageDraw.Draw(layer)
    d.rounded_rectangle([x, y, x + side + 80 + d.textlength(words, font=small), y + h], radius=26, fill=(6, 20, 34, 216), outline=(255, 255, 255, 36), width=2)
    img = Image.alpha_composite(img, layer)
    icon = OUT / "_social_icon.png"
    subprocess.run([EXE, "--size", "512x512", "--icon", str(icon)], check=True)
    img.alpha_composite(Image.open(icon).convert("RGBA").resize((side, side), Image.LANCZOS), (x + 20, y + 20))
    icon.unlink()
    d = ImageDraw.Draw(img)
    d.text((x + side + 43, y + 8), "PC Aquarium", font=title, fill=(255, 255, 255, 255))
    d.text((x + side + 46, y + h - 55), words, font=small, fill=(214, 236, 248, 255))
    img.alpha_composite(make_cursor(2.6), (int(px) - x0, int(py) - y0))
    # No chroma subsampling: it would smear the small coloured text and the flags.
    img.convert("RGB").save(OUT / "social-preview.jpg", quality=92, subsampling=0, optimize=True, progressive=True)
    print(f"social-preview.jpg: {W}x{H}, {(OUT / 'social-preview.jpg').stat().st_size / 1e6:.2f} MB", flush=True)

# ------------------------------------------------------------------------- clips and the showreel
video = Video(OUT / "_showreel_master.mp4", (1280, 720)) if "reel" in WANT else None
CLEAN = ["--labels", "off", "--no-panel", "--hour", "10.5"]

if "hero" in WANT or video:
    keep = scene("swim", 10, ["--labels", "big", "--hour", "10.5"], (896, 504), "PC Aquarium: every running program is a fish", video, warm=50)
    if "hero" in WANT:
        save_webp(OUT / "hero.webp", keep, 15, 54)

if "hover" in WANT or video:
    # The whale swims by on the left here, so its card opens beside the panel.
    keep = scene("hover", 9, ["--labels", "off", "--hour", "10.5", "--hover", "chrome", "--ui-scale", "1.15"], (896, 504), "Hover a fish or a flag to see who it is and where it connects", video, warm=116.5)
    if "hover" in WANT:
        save_webp(OUT / "hover.webp", keep, 15, 58)

if "jellyfish" in WANT or video:
    # The first half of a hover scene: the pointer goes to the jellyfish and rests on it. The sample GPU
    # load and its memory peak together around second 67. The frame is drawn larger and cut down to
    # the jellyfish, its card and the fish near them.
    keep = scene("hover", 7, ["--labels", "off", "--no-panel", "--hour", "10.5", "--hover", "gpu", "--ui-scale", "1.9"], (896, 504), "The jellyfish is your graphics card", video, warm=64.8, size=(1920, 1080), cut=(60, 40, 1440, 810), length=14)
    if "jellyfish" in WANT:
        save_webp(OUT / "jellyfish.webp", keep, 15, 58)

if "feed" in WANT or video:
    keep = scene("feed", 8, CLEAN, (640, 360), "Left click: drop food", video, warm=40)
    if "feed" in WANT:
        save_webp(OUT / "feed.webp", keep, 15, 60)

if "startle" in WANT or video:
    keep = scene("startle", 6, CLEAN, (640, 360), "Right click: startle them", video, warm=75)
    if "startle" in WANT:
        save_webp(OUT / "startle.webp", keep, 15, 60)

if "daynight" in WANT or video:
    keep = scene("daynight", 12, ["--labels", "off", "--no-panel"], (640, 360), None, video, warm=45, clock=True)
    if "daynight" in WANT:
        save_webp(OUT / "day-night.webp", keep, 15, 54)

if "screens" in WANT or video:
    # The aquarium stretched over two screens is rendered at half size (1920×542) and shown as two monitors.
    size, seconds = (1920, 542), 9
    total = int(seconds * FPS)
    keep = []
    for n, (info, rgb) in enumerate(frames("swim", size, seconds, ["--labels", "big", "--hour", "10.5", "--hud-area", "0,0,960,540", "--ui-scale", "0.5"], warm=62)):
        if n % 2 == 0:
            keep.append(monitors(rgb, (1200, 394), 562, 13, gap=24, bezel=8))
        if video is not None:
            img = monitors(rgb, (1280, 720), 596, 150)
            pill(ImageDraw.Draw(img, "RGBA"), 28, 644, "One wide aquarium across all your screens", font(27), 46)
            video.add(fade(img, n, total))
    if "screens" in WANT:
        save_webp(OUT / "two-screens.webp", keep, 15, 54)

if video:
    video.finish(OUT / "showreel.mp4")

# -------------------------------------------------------------------------------- social clip
if "clip" in WANT:
    # A short clip to post on social sites, which take far larger files than a README does: full HD,
    # one idea per caption, and no fade from black, because the first frame is what a paused player
    # shows. Frames are rendered one and a half times larger and scaled down, which smooths the water.
    W, H, SS = 1920, 1080, 1.5
    big = (int(W * SS), int(H * SS))
    # The program's own notices stay above the bottom strip, which belongs to the captions.
    look = ["--labels", "big", "--hour", "10.5", "--ui-scale", str(2 * SS), "--hud-area", f"0,0,{big[0]},{int(950 * SS)}"]
    # Two takes of one continuous swim: warming up takes 30 steps a second, so the second take starts on
    # the step the first one ends on. From second 115 on the browser whale is near, in profile and alone
    # under the pointer, and its card opens clear of the panel.
    takes = [("swim", 3.0, 112.0, []), ("hover", 9.8, 115.0, ["--hover", "chrome"])]
    captions = [(0.0, "Every program running on your PC is a fish"), (4.4, "Size is memory, speed is CPU"), (8.2, "Every bubble is a network connection")]

    def strip(text):
        layer = Image.new("RGBA", (W, H), (0, 0, 0, 0))
        d, f = ImageDraw.Draw(layer), font(54)
        pill(d, (W - d.textlength(text, font=f)) / 2 - 92 * 0.4, 962, text, f, 92)
        return layer

    def faded(layer, k):
        if k >= 1.0:
            return layer
        out = layer.copy()
        out.putalpha(layer.getchannel("A").point(lambda v: int(v * max(0.0, k))))
        return out

    strips = [(int(round(at * FPS)), strip(text)) for at, text in captions]
    pointer = make_cursor(1.9 * H / 720)
    path = OUT / "social-clip.mp4"
    # Colours are written, and labelled, as BT.709, which is what players assume for HD video. Four
    # reference frames keep it within level 4.1, which every phone plays.
    enc = subprocess.Popen(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "rawvideo", "-pix_fmt", "rgb24", "-s", f"{W}x{H}", "-r", str(FPS), "-i", "-",
         "-vf", "scale=out_color_matrix=bt709:out_range=tv,format=yuv420p,setparams=colorspace=bt709:color_primaries=bt709:color_trc=bt709:range=tv",
         "-c:v", "libx264", "-preset", "slow", "-refs", "4", "-level", "4.1", "-crf", "20", "-maxrate", "16M", "-bufsize", "32M", "-movflags", "+faststart", "-an", str(path)],
        stdin=subprocess.PIPE)
    n = 0
    for name, seconds, warm, extra in takes:
        for shown, (info, rgb) in enumerate(frames(name, big, seconds, look + extra, warm)):
            img = Image.fromarray(rgb, "RGB").resize((W, H), Image.LANCZOS).convert("RGBA")
            # A caption fades out before the next one fades in: two texts never show at once.
            now = max(i for i, (start, _) in enumerate(strips) if start <= n)
            k = 1.0 if now == 0 else min(1.0, (n - strips[now][0] + 1) / 5)
            if now + 1 < len(strips):
                k = min(k, (strips[now + 1][0] - n - 1) / 5)
            img.alpha_composite(faded(strips[now][1], k))
            if info["cursor"]:
                # The pointer fades in where its take begins instead of popping up.
                img.alpha_composite(faded(pointer, (shown + 1) / 8), (int(info["cursor"][0] / SS), int(info["cursor"][1] / SS)))
            enc.stdin.write(img.convert("RGB").tobytes())
            n += 1
    enc.stdin.close()
    enc.wait()
    print(f"{path.name}: {W}x{H}, {n / FPS:.1f} s, {path.stat().st_size / 1e6:.1f} MB", flush=True)
