import json
import random
import sys
from pathlib import Path

LANES = 7
ROWS = 350
ROW_OFFSET = 2
ROW_LENGTH = 20.0
BASE_SPEED = 60.0
RAMP_SECONDS = 1.5
CONTACT_LEAD = 1.5

INTRO_BARS = range(1, 4)
HILL_BARS = (16, 17, 18)
CLIMB_LANES = {24: range(0, 5), 25: range(1, 6), 26: range(2, 7), 27: range(1, 7)}
CLIMB_PEAK = 17
JUMP_BAR = 28
JUMP_LANDING = 11
NARROW_BARS = range(29, 37)
HOLE_BARS = {3: 2, 7: 2, 11: 2, 15: 2, 19: 2, 23: 2, 30: 1, 32: 2, 34: 1, 36: 2, 40: 2, 41: 1}
OBSTACLES_PER_BAR = {
    **{b: 0 for b in range(0, 4)},
    **{b: 1 for b in range(4, 12)},
    **{b: 2 for b in range(12, 16)},
    **{b: 1 for b in range(16, 24)},
    **{b: 0 for b in range(24, 29)},
    **{b: 1 for b in range(29, 37)},
    **{b: 2 for b in range(37, 42)},
}
ENEMY_BARS = set(range(12, 16)) | set(range(37, 42))


class Level:
    def __init__(self):
        self.heights = [[0.0] * LANES for _ in range(ROWS)]
        self.objects = [["."] * LANES for _ in range(ROWS)]

    def set_lanes(self, row, lanes, height):
        lanes = set(lanes)
        for lane in range(LANES):
            self.heights[row][lane] = height if lane in lanes else None

    def has_road(self, row, lane):
        return 0 <= row < ROWS and 0 <= lane < LANES and self.heights[row][lane] is not None

    def lanes(self, row):
        return [lane for lane in range(LANES) if self.has_road(row, lane)]

    def solid(self, row, lane):
        return all(self.has_road(r, lane) for r in (row - 1, row, row + 1) if 0 <= r < ROWS)


def bar_rows(bar):
    start = 8 * bar - ROW_OFFSET
    return [r for r in range(start, start + 8) if 0 <= r < ROWS]


def build_terrain(level):
    for bar in HILL_BARS:
        for i, row in enumerate(bar_rows(bar)):
            step = (bar - HILL_BARS[0]) * 8 + i
            height = min(step + 1, 8) if step < 16 else max(8 - (step - 15), 0)
            level.set_lanes(row, range(LANES), height)

    climb_start = bar_rows(min(CLIMB_LANES))[0] + 14
    for bar, lanes in CLIMB_LANES.items():
        for row in bar_rows(bar):
            level.set_lanes(row, lanes, min(max(row - climb_start + 1, 0), CLIMB_PEAK))

    jump = bar_rows(JUMP_BAR)
    level.set_lanes(jump[0], [], 0)
    for i, row in enumerate(jump[1:]):
        level.set_lanes(row, range(LANES), max(JUMP_LANDING - 2 * i, 0))

    for bar in NARROW_BARS:
        for row in bar_rows(bar):
            level.set_lanes(row, range(1, LANES - 1), 0)


def melody_lanes(analysis):
    lanes = [None] * ROWS
    lane = LANES // 2
    previous = None
    for row in range(ROWS):
        k = row + ROW_OFFSET
        if k >= len(analysis):
            break
        pitch = analysis[k]["pitch"]
        if pitch is None:
            previous = None
            continue
        anchor = round(LANES // 2 + (pitch - 69) / 3)
        if previous is None:
            lane += max(-2, min(2, anchor - lane))
        elif analysis[k]["onset"]:
            interval = pitch - previous
            size = abs(interval)
            step = 0 if size == 0 else 1 if size <= 2 else 2 if size <= 5 else 3
            lane += step if interval > 0 else -step
            if lane < 0 or lane >= LANES:
                lane = max(0, min(LANES - 1, lane))
        if bar_start(row) and previous is not None:
            lane += (anchor > lane) - (anchor < lane)
        previous = pitch
        lanes[row] = lane
    return lanes


def bar_start(row):
    return (row + ROW_OFFSET) % 8 == 0


def recorded_lanes(path):
    lanes = [None] * ROWS
    for row, line in enumerate(path.read_text().split()):
        if row < ROWS and line != ".":
            lanes[row] = float(line)
    return lanes


def fit_path(level, wanted):
    path = [None] * ROWS
    lane = LANES // 2
    for row in range(ROWS):
        open_lanes = level.lanes(row)
        if not open_lanes:
            continue
        target = wanted[row] if wanted[row] is not None else lane
        target = min(max(round(target), open_lanes[0]), open_lanes[-1])
        lane = min(open_lanes, key=lambda l: abs(l - target))
        path[row] = lane
    return path


def route(path, row):
    lanes = set()
    for r in (row - 1, row, row + 1):
        if 0 <= r < ROWS and path[r] is not None:
            lanes.add(path[r])
    if not lanes:
        return set()
    return set(range(min(lanes), max(lanes) + 1))


def accent(analysis, row):
    k = row + ROW_OFFSET
    if k >= len(analysis):
        return 0.0
    return analysis[k]["snare"] + 0.7 * analysis[k]["kick"]


def place_food(level, path, analysis, wanted):
    for row in range(ROWS):
        k = row + ROW_OFFSET
        if k >= len(analysis) or path[row] is None or wanted[row] is None:
            continue
        if bar_of(row) == JUMP_BAR or (bar_of(row) == JUMP_BAR - 1 and row == bar_rows(JUMP_BAR - 1)[-1]):
            continue
        if level.solid(row, path[row]):
            level.objects[row][path[row]] = "F"


def bar_of(row):
    return (row + ROW_OFFSET) // 8


def punch_holes(level, path, analysis):
    for bar, count in HOLE_BARS.items():
        rows = [r for r in bar_rows(bar)[1:-1] if path[r] is not None]
        rows.sort(key=lambda r: -accent(analysis, r))
        chosen = []
        for row in rows:
            if all(abs(row - other) >= 3 for other in chosen):
                chosen.append(row)
            if len(chosen) == count:
                break
        for row in chosen:
            keep = route(path, row)
            if len(keep) == 1:
                lane = next(iter(keep))
                keep.add(lane + 1 if lane < LANES // 2 else lane - 1)
            for lane in level.lanes(row):
                if lane not in keep:
                    level.heights[row][lane] = None
                    for r in (row - 1, row, row + 1):
                        if 0 <= r < ROWS:
                            level.objects[r][lane] = "."


def place_obstacles(level, path, analysis, rng):
    for bar, count in OBSTACLES_PER_BAR.items():
        rows = [r for r in bar_rows(bar) if path[r] is not None]
        rows.sort(key=lambda r: -accent(analysis, r))
        placed = 0
        for row in rows:
            if placed == count:
                break
            if accent(analysis, row) < 0.6:
                break
            if any(level.objects[r][l] in "BE" for r in (row - 1, row + 1) if 0 <= r < ROWS for l in range(LANES)):
                continue
            blocked = route(path, row)
            blocked |= {min(blocked) - 1, max(blocked) + 1}
            options = [l for l in level.lanes(row) if l not in blocked and level.solid(row, l)]
            if not options:
                continue
            kind = "E" if bar in ENEMY_BARS and rng.random() < 0.5 else "B"
            for lane in rng.sample(options, min(len(options), rng.choice((1, 2)))):
                level.objects[row][lane] = kind
            placed += 1


def cell(value):
    if value is None:
        return "-"
    return str(int(value)) if float(value).is_integer() else f"{value:g}"


def write_grid(path, rows):
    path.write_text("".join("".join(c.ljust(5) for c in row[:-1]) + row[-1] + "\n" for row in rows))


def level_start_z(data):
    eighth, first = data["eighth"], data["first"]
    middle = ROWS / 2
    target = first + (middle + ROW_OFFSET) * eighth
    arrival = RAMP_SECONDS + middle * ROW_LENGTH / BASE_SPEED
    return (arrival - target) * BASE_SPEED - CONTACT_LEAD


def main():
    repo = Path(__file__).resolve().parents[2]
    args = sys.argv[1:]
    data = json.loads(Path(args[0] if args else Path(__file__).parent / "song_analysis.json").read_text())
    out_dir = Path(args[1]) if len(args) > 1 else repo / "assets" / "levels"
    recording = Path(args[2]) if len(args) > 2 else out_dir / "level1_recording.txt"
    analysis = data["eighths"]
    rng = random.Random(7)

    level = Level()
    build_terrain(level)
    if recording and recording.exists():
        recorded = recorded_lanes(recording)
        melody = melody_lanes(analysis)
        wanted = [None if m is None else m if r is None else r for r, m in zip(recorded, melody)]
        covered = sum(r is not None for r in recorded)
        source = f"recording {recording.name} ({covered} rows, melody for the rest)"
    else:
        wanted = melody_lanes(analysis)
        source = "melody"
    path = fit_path(level, wanted)

    place_food(level, path, analysis, wanted)
    punch_holes(level, path, analysis)
    place_obstacles(level, path, analysis, rng)

    for row in range(ROWS):
        for lane in range(LANES):
            if level.objects[row][lane] != "." and not level.has_road(row, lane):
                raise SystemExit(f"object without road at row {row} lane {lane}")

    write_grid(out_dir / "level1.txt", [[cell(h) for h in row] for row in level.heights])
    write_grid(out_dir / "level1_objects.txt", level.objects)
    counts = {kind: sum(row.count(kind) for row in level.objects) for kind in "FBE"}
    holes = sum(row.count(None) for row in level.heights)
    print(f"path from {source}: food {counts['F']}, hydrants {counts['B']}, enemies {counts['E']}, hole cells {holes}")
    print(f"LEVEL_START_Z should be {level_start_z(data):.1f}")


if __name__ == "__main__":
    main()
