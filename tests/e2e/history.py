import time

DAYS = [(4980, 900, 240), (14400, 3600, 600), (18000, 2400, 300), (9000, 5400, 900), (21600, 3000, 600), (7200, 600, 120)]


def write(world, now=None):
    now = now or time.time()
    days = [
        f"{time.strftime('%Y-%m-%d', time.localtime(now - ago * 86400))} {upright} {slouch} {tilted} 600 420 1800\n"
        for ago, (upright, slouch, tilted) in enumerate(DAYS)
    ]
    (world.data / "days").write_text("".join(days))
    line = ["."] * 1440
    for hour, kind in ((0, "u"), (1, "s"), (2, "a"), (3, "u")):
        line[hour * 60 : hour * 60 + 40] = kind * 40
    (world.data / "today").write_text(f"{time.strftime('%Y-%m-%d', time.localtime(now))} {''.join(line)}\n")
    return line
