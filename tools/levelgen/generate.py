import json
import math
import random
import statistics
import sys
from dataclasses import dataclass, field
from pathlib import Path

LANES = 7
BASE_SPEED = 60.0
RAMP_SECONDS = 1.5
RAMP_DISTANCE = 90.0
CONTACT_LEAD = 1.5
MIN_START_Z = 20.0
TAIL_ROWS = 4
WEAVE_PERIOD = 8
ROLL_PERIOD = 16
KICKER_HEIGHT = 3.0
MELODY_BEND = 1.5


class Song:
    def __init__(self, data):
        self.eighths = data["eighths"]
        self.eighth = data["eighth"]
        self.first = data["first"]
        self.row_length = BASE_SPEED * self.eighth
        lead_in = (RAMP_SECONDS - self.first) * BASE_SPEED - CONTACT_LEAD
        self.row_offset = max(0, math.floor((lead_in - MIN_START_Z) / self.row_length))
        self.rows = len(self.eighths) - self.row_offset + TAIL_ROWS
        self.start_z = lead_in - self.row_offset * self.row_length

    def at(self, row):
        k = row + self.row_offset
        return self.eighths[k] if 0 <= k < len(self.eighths) else None

    def bar_rows(self, bar):
        start = 8 * bar - self.row_offset
        return [r for r in range(start, start + 8) if 0 <= r < self.rows]

    def bar_of(self, row):
        return (row + self.row_offset) // 8

    def is_bar_start(self, row):
        return (row + self.row_offset) % 8 == 0

    def accent(self, row):
        e = self.at(row)
        return 0.0 if e is None else e["snare"] + 0.7 * e["kick"]

    def in_ramp(self, row):
        return row * self.row_length - self.start_z < RAMP_DISTANCE


class Level:
    def __init__(self, rows):
        self.rows = rows
        self.heights = [[0.0] * LANES for _ in range(rows)]
        self.objects = [["."] * LANES for _ in range(rows)]

    def set_lanes(self, row, lanes, height):
        lanes = set(lanes)
        for lane in range(LANES):
            self.heights[row][lane] = height if lane in lanes else None

    def has_road(self, row, lane):
        return 0 <= row < self.rows and 0 <= lane < LANES and self.heights[row][lane] is not None

    def height_of(self, row):
        heights = [h for h in self.heights[row] if h is not None]
        return max(heights) if heights else 0.0

    def lanes(self, row):
        return [lane for lane in range(LANES) if self.has_road(row, lane)]

    def solid(self, row, lane):
        return all(self.has_road(r, lane) for r in (row - 1, row, row + 1) if 0 <= r < self.rows)


@dataclass
class Plan:
    terrain: object
    hole_bars: dict
    obstacles_per_bar: dict
    weave: dict
    roll: dict
    kicker_bars: set
    enemy_bars: set = field(default_factory=set)
    quiet_bars: set = field(default_factory=set)


def level1_terrain(level, song):
    hill = (16, 17, 18)
    for bar in hill:
        for i, row in enumerate(song.bar_rows(bar)):
            step = (bar - hill[0]) * 8 + i
            height = min(step + 1, 8) if step < 16 else max(8 - (step - 15), 0)
            level.set_lanes(row, range(LANES), height)

    climb_lanes = {24: range(0, 5), 25: range(1, 6), 26: range(2, 7), 27: range(1, 7)}
    climb_start = song.bar_rows(24)[0] + 14
    for bar, lanes in climb_lanes.items():
        for row in song.bar_rows(bar):
            level.set_lanes(row, lanes, min(max(row - climb_start + 1, 0), 17))

    jump = song.bar_rows(28)
    level.set_lanes(jump[0], [], 0)
    for i, row in enumerate(jump[1:]):
        level.set_lanes(row, range(LANES), max(11 - 2 * i, 0))

    for bar in range(29, 37):
        for row in song.bar_rows(bar):
            level.set_lanes(row, range(1, LANES - 1), level.height_of(row))


def level2_terrain(level, song):
    swell = [row for bar in range(13, 23) for row in song.bar_rows(bar)]
    top = 21.0
    for i, row in enumerate(swell):
        trend = top * (i + 1) / len(swell)
        fade = min(1.0, (len(swell) - 1 - i) / 8)
        wave = 2.2 * fade * math.sin(2 * math.pi * i / 8)
        height = max(0.0, round((trend + wave) * 2) / 2)
        level.set_lanes(row, range(LANES), height)

    islands = [(23, range(0, 5), 14), (25, range(2, 7), 7), (27, range(LANES), 0)]
    for n, (bar, lanes, height) in enumerate(islands):
        end_bar = islands[n + 1][0] if n + 1 < len(islands) else 29
        rows = [row for b in range(bar, end_bar) for row in song.bar_rows(b)]
        level.set_lanes(rows[0], [], 0)
        for row in rows[1:]:
            level.set_lanes(row, lanes, height)

    for bar in range(29, 33):
        for row in song.bar_rows(bar):
            level.set_lanes(row, range(1, LANES - 1), level.height_of(row))


def budget(*spans):
    return {bar: count for bars, count in spans for bar in bars}


def roll_terrain(level, song, plan):
    amplitudes = [plan.roll.get(song.bar_of(row), 0.0) for row in range(level.rows)]
    for row in range(level.rows):
        envelope = min(amplitudes[max(0, row - 8) : row + 9])
        k = row + song.row_offset
        shape = (1 - math.cos(2 * math.pi * (k % ROLL_PERIOD) / ROLL_PERIOD)) / 2
        level.set_lanes(row, range(LANES), round(envelope * shape * 2) / 2)


def add_kickers(level, song, plan):
    for bar in plan.kicker_bars:
        crest = song.bar_rows(bar)[0]
        for row, lift in ((crest - 2, KICKER_HEIGHT / 2), (crest - 1, KICKER_HEIGHT), (crest, KICKER_HEIGHT)):
            for lane in level.lanes(row):
                level.heights[row][lane] += lift


PLANS = {
    1: Plan(
        terrain=level1_terrain,
        hole_bars={3: 2, 7: 2, 11: 2, 15: 2, 19: 2, 23: 2, 30: 1, 32: 2, 34: 1, 36: 2, 40: 2, 41: 1},
        obstacles_per_bar=budget(
            (range(0, 4), 0),
            (range(4, 12), 1),
            (range(12, 16), 2),
            (range(16, 24), 1),
            (range(24, 29), 0),
            (range(29, 37), 1),
            (range(37, 42), 2),
        ),
        weave=budget(
            (range(0, 4), 1.5),
            (range(4, 12), 2.5),
            (range(12, 16), 3.0),
            (range(16, 19), 2.0),
            (range(19, 24), 3.0),
            (range(24, 28), 1.5),
            (range(29, 37), 2.0),
            (range(37, 44), 3.0),
        ),
        roll=budget(
            (range(4, 12), 2.0),
            (range(12, 16), 2.5),
            (range(19, 24), 3.0),
            (range(29, 37), 2.0),
            (range(37, 43), 3.0),
        ),
        kicker_bars={5, 9, 13, 21, 31, 35, 38, 42},
        enemy_bars=set(range(12, 16)) | set(range(37, 42)),
        quiet_bars={28},
    ),
    2: Plan(
        terrain=level2_terrain,
        hole_bars={6: 2, 10: 2, 12: 1, 16: 1, 20: 1, 30: 1, 32: 1},
        obstacles_per_bar=budget(
            (range(0, 3), 0),
            (range(3, 13), 1),
            (range(13, 23), 1),
            (range(23, 29), 0),
            (range(29, 33), 2),
            (range(33, 37), 0),
        ),
        weave=budget(
            (range(0, 3), 1.5),
            (range(3, 13), 2.5),
            (range(13, 23), 2.5),
            (range(23, 29), 1.0),
            (range(29, 33), 2.0),
            (range(33, 38), 1.5),
        ),
        roll=budget(
            (range(3, 13), 2.0),
            (range(29, 33), 1.5),
            (range(33, 36), 1.0),
        ),
        kicker_bars={4, 8, 11, 29, 31},
        enemy_bars=set(range(9, 13)) | set(range(29, 33)),
    ),
}


def weave_lanes(song, plan):
    lanes = [None] * song.rows
    for row in range(song.rows):
        e = song.at(row)
        if e is None:
            continue
        bar = song.bar_of(row)
        amplitude = plan.weave.get(bar, 0.0)
        k = row + song.row_offset
        direction = 1 if (k // 32) % 2 == 0 else -1
        sweep = direction * amplitude * math.sin(2 * math.pi * (k % WEAVE_PERIOD) / WEAVE_PERIOD)
        bend = 0.0
        bar_pitches = [song.at(r)["pitch"] for r in song.bar_rows(bar) if song.at(r) and song.at(r)["pitch"] is not None]
        if e["pitch"] is not None and bar_pitches:
            bend = (e["pitch"] - statistics.mean(bar_pitches)) / 4
            bend = max(-MELODY_BEND, min(MELODY_BEND, bend))
        lanes[row] = max(0.0, min(LANES - 1.0, LANES // 2 + sweep + bend))
    return lanes


def recorded_lanes(path, rows):
    lanes = [None] * rows
    for row, line in enumerate(path.read_text().split()):
        if row < rows and line != ".":
            lanes[row] = float(line)
    return lanes


def fit_path(level, wanted):
    path = [None] * level.rows
    lane = LANES // 2
    for row in range(level.rows):
        open_lanes = level.lanes(row)
        if not open_lanes:
            continue
        target = wanted[row] if wanted[row] is not None else lane
        target = min(max(round(target), open_lanes[0]), open_lanes[-1])
        lane = min(open_lanes, key=lambda l: abs(l - target))
        path[row] = lane
    return path


def route(path, row):
    lanes = {path[r] for r in (row - 1, row, row + 1) if 0 <= r < len(path) and path[r] is not None}
    return set(range(min(lanes), max(lanes) + 1)) if lanes else set()


def place_food(level, song, plan, path):
    for row in range(level.rows):
        e = song.at(row)
        if path[row] is None or e is None or song.in_ramp(row):
            continue
        on_beat = (row + song.row_offset) % 2 == 0
        if e["pitch"] is None and not on_beat:
            continue
        if song.bar_of(row) in plan.quiet_bars:
            continue
        if level.solid(row, path[row]):
            level.objects[row][path[row]] = "F"


def punch_holes(level, song, plan, path):
    for bar, count in plan.hole_bars.items():
        rows = [r for r in song.bar_rows(bar)[1:-1] if path[r] is not None]
        rows.sort(key=lambda r: -song.accent(r))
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
                        if 0 <= r < level.rows:
                            level.objects[r][lane] = "."


def place_obstacles(level, song, plan, path, rng):
    for bar, count in plan.obstacles_per_bar.items():
        rows = [r for r in song.bar_rows(bar) if path[r] is not None and not song.in_ramp(r)]
        rows.sort(key=lambda r: -song.accent(r))
        placed = 0
        for row in rows:
            if placed == count or song.accent(row) < 0.6:
                break
            neighbours = [r for r in (row - 1, row + 1) if 0 <= r < level.rows]
            if any(level.objects[r][l] in "BE" for r in neighbours for l in range(LANES)):
                continue
            blocked = route(path, row)
            blocked |= {min(blocked) - 1, max(blocked) + 1}
            options = [l for l in level.lanes(row) if l not in blocked and level.solid(row, l)]
            if not options:
                continue
            kind = "E" if bar in plan.enemy_bars and rng.random() < 0.5 else "B"
            for lane in rng.sample(options, min(len(options), rng.choice((1, 2)))):
                level.objects[row][lane] = kind
            placed += 1


def cell(value):
    if value is None:
        return "-"
    return str(int(value)) if float(value).is_integer() else f"{value:g}"


def write_grid(path, rows):
    path.write_text("".join("".join(c.ljust(5) for c in row[:-1]) + row[-1] + "\n" for row in rows))


def main():
    number = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    plan = PLANS[number]
    here = Path(__file__).resolve().parent
    levels_dir = here.parents[1] / "assets" / "levels"
    song = Song(json.loads((here / f"level{number}_analysis.json").read_text()))
    recording = levels_dir / f"level{number}_recording.txt"

    level = Level(song.rows)
    roll_terrain(level, song, plan)
    plan.terrain(level, song)
    add_kickers(level, song, plan)
    weave = weave_lanes(song, plan)
    if recording.exists():
        recorded = recorded_lanes(recording, song.rows)
        wanted = [w if r is None else r for r, w in zip(recorded, weave)]
        covered = sum(r is not None for r in recorded)
        source = f"{recording.name} ({covered} rows, weave for the rest)"
    else:
        wanted = weave
        source = "weave"
    path = fit_path(level, wanted)

    rng = random.Random(number * 7)
    place_food(level, song, plan, path)
    punch_holes(level, song, plan, path)
    place_obstacles(level, song, plan, path, rng)

    for row in range(level.rows):
        for lane in range(LANES):
            if level.objects[row][lane] != "." and not level.has_road(row, lane):
                raise SystemExit(f"object without road at row {row} lane {lane}")

    write_grid(levels_dir / f"level{number}.txt", [[cell(h) for h in row] for row in level.heights])
    write_grid(levels_dir / f"level{number}_objects.txt", level.objects)
    counts = {kind: sum(row.count(kind) for row in level.objects) for kind in "FBE"}
    holes = sum(row.count(None) for row in level.heights)
    print(f"level {number} path from {source}: food {counts['F']}, hydrants {counts['B']}, enemies {counts['E']}, hole cells {holes}")
    print(f"LevelDef: row_length {song.row_length:.3f}, start_z {song.start_z:.1f}")


if __name__ == "__main__":
    main()
