#!/usr/bin/env python3
"""Seeded synthetic dataset generator for whatNext stress tests.

Produces fake chat archives at escalating scale tiers (10k / 100k /
1M messages, up to 10k chats) for the performance tooling in
WAVE-0.7.0 Pillar 4 (RIF-81). Same seed means same dataset on any
machine: the generator uses only ``random.Random(seed)`` and fixed
base timestamps, so measurements taken from two runs with the same
seed are comparable.

Outputs (in the ``--out`` directory):

- ``chats.jsonl``: one chat per line (DMs, groups, channels,
  broadcasts; one huge group; one heaviest chat).
- ``messages.jsonl``: one message per line, in per-chat time order.
- ``manifest.json``: seed, tier, counts, probe search terms with
  planted hit counts, per-file SHA-256, build time and on-disk size.

Schema version 1 is documented in ``tools/perf/synthgen.md``.

The data is invented, never real: names come from a fixed list of
common foreign given and family names, group titles are invented,
message bodies are assembled from fixed fragments, and media
references point at ``synth/<seed>/media/...`` paths that carry no
real bytes and no real keys. Nothing here can be fetched, and no
owner data is ever read. The store loader
(``crates/store/tests/perf_synthgen.rs``) maps these rows onto the
real ``LiveChat`` / ``LiveMessage`` types and upserts them into a
real store, which is what makes the dataset a load test rather
than a pile of JSON.

Usage:

    python3 tools/perf/synthgen.py --tier 10k --seed 7 --out /tmp/synth-10k
    python3 tools/perf/synthgen.py --tier 1m --seed 7 --out /tmp/synth-1m
    python3 tools/perf/synthgen.py --tier 10k --seed 7 --out /tmp/synth-10k --verify

Tiers and defaults: 10k messages over 500 chats, 100k over 2000,
1m over 10000. ``--chats`` overrides the chat count; ``--members``
sizes the huge group (default 2000). The heaviest chat always
carries 10 percent of the tier's messages (100k at the 1m tier),
which is the conversation scenario S4 in the stress catalog opens.
"""

import argparse
import hashlib
import json
import random
import sys
import time
from pathlib import Path

SCHEMA_VERSION = 1
BASE_TS = 1_700_000_000
TIERS = {"10k": (10_000, 500), "100k": (100_000, 2_000), "1m": (1_000_000, 10_000)}
HEAVIEST_SHARE = 0.10
COMMON_TERM = "meridian-briefing"
RARE_TERM = "zephyr-quay-7"

FIRST_NAMES = [
    "Emma", "Liam", "Olivia", "Noah", "Ava", "James", "Sophia", "Lucas",
    "Mia", "Ethan", "Isabella", "Mason", "Harper", "Logan", "Evelyn",
    "Jack", "Ella", "Owen", "Grace", "Henry", "Chloe", "Leo", "Penelope",
    "Ryan", "Layla", "Adam", "Nora", "Nathan", "Zoey", "Caleb", "Hannah",
    "Christian", "Lily", "Hunter", "Addison", "Eli", "Aubrey", "Aaron",
    "Ellie", "Charles", "Stella", "Thomas", "Natalie", "Connor", "Leah",
    "Josiah", "Savannah", "Ian", "Brooklyn", "Brayden", "Bella", "Colton",
    "Claire", "Dominic", "Skylar", "Austin", "Lucy", "Evan", "Paisley",
    "Vincent", "Everly", "Micah", "Anna",
]

LAST_NAMES = [
    "Smith", "Johnson", "Williams", "Brown", "Jones", "Garcia", "Miller",
    "Davis", "Rodriguez", "Martinez", "Hernandez", "Lopez", "Gonzalez",
    "Wilson", "Anderson", "Thomas", "Taylor", "Moore", "Jackson", "Martin",
    "Lee", "Perez", "Thompson", "White", "Harris", "Sanchez", "Clark",
    "Ramirez", "Lewis", "Robinson", "Walker", "Young", "Allen", "King",
    "Wright", "Scott", "Torres", "Nguyen", "Hill", "Flores", "Green",
    "Adams", "Nelson", "Baker", "Hall", "Rivera", "Campbell", "Mitchell",
    "Carter", "Roberts", "Gomez", "Phillips", "Evans", "Turner", "Diaz",
    "Parker", "Cruz", "Edwards", "Collins", "Reyes", "Stewart", "Morris",
]

GROUP_TITLES = [
    "Weekend Plans", "Book Club", "Hiking Crew", "Family Chat",
    "Project Aurora", "Sunday League", "Cooking Club", "Study Group",
    "Road Trip", "Photography", "Game Night", "Running Club",
    "Neighbourhood Watch", "Apartment Block", "Alumni 2021",
    "Band Practice", "Chess Club", "Garden Society", "Film Club",
    "Volunteers",
]

CHANNEL_TITLES = [
    "Daily Briefing", "City News", "Tech Digest", "Match Centre",
    "Weather Now", "Market Watch", "Trail Reports", "Cinema Listings",
]

BODY_OPENERS = [
    "Hey, quick question", "Just checking in", "Morning all",
    "Did you see this", "Quick update", "So, about tomorrow",
    "I was thinking", "Heads up", "Funny story", "One more thing",
    "Not sure if you saw", "Sharing this here", "Long time no see",
    "Okay so", "Right, listen",
]

BODY_TOPICS = [
    "the plan for the weekend is still on",
    "the tickets are booked and the confirmation came through",
    "the report needs one more pass before Friday",
    "the photos from last night turned out great",
    "the train leaves at half past seven from the north platform",
    "the new cafe on the corner is worth a visit",
    "the meeting moved to Thursday morning",
    "the delivery arrived earlier than expected",
    "the homework is due on Monday and I have half of it done",
    "the car needs a service before the trip",
    "the playlist for the drive is finally ready",
    "the keys are with the neighbour until Sunday",
]

BODY_CLOSERS = [
    "Let me know what you think.",
    "No rush, reply when you can.",
    "I will send the details later.",
    "Does that work for everyone?",
    "Ping me if anything changes.",
    "We can sort the rest tomorrow.",
    "Sounds good to me either way.",
    "Let us keep it simple this time.",
]

POLL_QUESTIONS = [
    "Pizza or tacos on Friday?",
    "Morning hike or evening walk?",
    "Which film should we watch?",
    "Beach house or mountain cabin?",
    "Should we move the call to Thursday?",
    "Who is bringing the snacks?",
]

EVENT_NAMES = [
    "Birthday dinner", "Team offsite", "Housewarming", "Charity run",
    "Book launch", "Wedding rehearsal", "Garage sale", "Quiz night",
]

PLACES = [
    ("Riverside Park", 51.5074, -0.1278),
    ("Central Library", 40.7128, -74.0060),
    ("Harbour Cafe", 43.6532, -79.3832),
    ("Old Mill Hall", 52.5200, 13.4050),
    ("Lakeside Pavilion", -33.8688, 151.2093),
    ("Northgate Station", 48.8566, 2.3522),
]

DOC_NAMES = [
    "agenda.pdf", "notes.docx", "invoice-1042.pdf", "slides-final.pptx",
    "contract-draft.pdf", "reading-list.pdf", "budget-2026.xlsx",
    "minutes-12-mar.pdf",
]

EMOJIS = ["👍", "❤️", "😂", "🙏", "🎉", "👏", "😮", "🔥"]


def sha256_file(path):
    digest = hashlib.sha256()
    with open(path, "rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def person_name(rng):
    return rng.choice(FIRST_NAMES) + " " + rng.choice(LAST_NAMES)


def dm_jid(rng, used):
    while True:
        number = "1555" + "".join(rng.choice("0123456789") for _ in range(7))
        jid = number + "@s.whatsapp.net"
        if jid not in used:
            used.add(jid)
            return jid


def group_jid(seed, index):
    return f"1203630{seed:02d}{index:06d}@g.us"


def channel_jid(seed, index):
    return f"1203630{seed:02d}{index:06d}@newsletter"


def broadcast_jid(seed, index):
    return f"synth-bcast-{seed}-{index}@broadcast"


def make_chats(rng, seed, chat_count, huge_members):
    """Build the chat roster. Returns (chats, heaviest_jid, huge_jid)."""
    chats = []
    used_numbers = set()
    heaviest_index = 0
    huge_index = 1
    for index in range(chat_count):
        roll = rng.random()
        if index == heaviest_index:
            kind = "dm"
        elif index == huge_index:
            kind = "group"
        elif roll < 0.65:
            kind = "dm"
        elif roll < 0.90:
            kind = "group"
        elif roll < 0.95:
            kind = "channel"
        else:
            kind = "broadcast"
        if kind == "dm":
            jid = dm_jid(rng, used_numbers)
            title = person_name(rng)
            member_count = 2
            members = None
        elif kind == "group":
            jid = group_jid(seed, index)
            title = rng.choice(GROUP_TITLES)
            if index == huge_index:
                member_count = huge_members
                members = [person_name(rng) for _ in range(huge_members)]
            else:
                member_count = rng.randint(3, 12)
                members = [person_name(rng) for _ in range(member_count)]
        elif kind == "channel":
            jid = channel_jid(seed, index)
            title = rng.choice(CHANNEL_TITLES)
            member_count = rng.randint(50, 5000)
            members = None
        else:
            jid = broadcast_jid(seed, index)
            title = rng.choice(GROUP_TITLES) + " (broadcast)"
            member_count = rng.randint(5, 40)
            members = None
        chat = {
            "jid": jid,
            "title": title,
            "kind": kind,
            "member_count": member_count,
            "preview": "",
            "timestamp": BASE_TS,
            "unread": 0,
            "archived": rng.random() < 0.05,
            "pinned": rng.random() < 0.03,
            "muted": rng.random() < 0.10,
        }
        if members is not None:
            chat["members"] = members
        chats.append(chat)
    heaviest_jid = chats[heaviest_index]["jid"]
    huge_jid = chats[huge_index]["jid"]
    return chats, heaviest_jid, huge_jid


def message_body(rng, index, plant_common, plant_rare):
    if plant_rare:
        return (
            f"Note to self: the {RARE_TERM} file is in the top drawer, "
            f"do not move it before the {COMMON_TERM} on Thursday."
        )
    body = (
        rng.choice(BODY_OPENERS) + ", " + rng.choice(BODY_TOPICS)
        + ". " + rng.choice(BODY_CLOSERS)
    )
    if plant_common:
        body += f" The {COMMON_TERM} is at nine, bring the notes."
    if rng.random() < 0.08:
        body += f" See https://example.com/synth/{index} for the details."
    if rng.random() < 0.05:
        body += " @15550001 can you confirm?"
    return body


def make_message(rng, seed, index, chat, sender_pool, ts, want_common, want_rare):
    """Build one message. Returns (message, planted_common, planted_rare).

    Probe terms only land in text messages: the store's search
    index covers text bodies (plus photo/video captions and
    document names), so a term planted in a poll question or an
    event name would never be searchable and the planted count
    would lie. A planting the kind roll discards is reported as
    not planted, and the caller counts only actual plantings.
    """
    msg_id = f"synth-{seed}-{index:07d}"
    from_me = rng.random() < 0.35
    sender = None
    sender_jid = None
    if not from_me:
        sender = rng.choice(sender_pool)
        sender_jid = chat.get("_sender_jid_for", {}).get(sender)
    roll = rng.random()
    if roll < 0.62:
        kind = "text"
    elif roll < 0.72:
        kind = "photo"
    elif roll < 0.77:
        kind = "video"
    elif roll < 0.81:
        kind = "voice"
    elif roll < 0.85:
        kind = "document"
    elif roll < 0.89:
        kind = "sticker"
    elif roll < 0.92:
        kind = "poll"
    elif roll < 0.94:
        kind = "event"
    elif roll < 0.96:
        kind = "location"
    elif roll < 0.97:
        kind = "contact"
    else:
        kind = "text"
    planted_common = want_common and kind == "text"
    planted_rare = want_rare and kind == "text"
    body = message_body(rng, index, planted_common, planted_rare)
    msg = {
        "id": msg_id,
        "chat_jid": chat["jid"],
        "sender": sender,
        "sender_jid": sender_jid,
        "body": body,
        "timestamp": ts,
        "from_me": from_me,
        "kind": kind,
        "caption": None,
        "seconds": 0,
        "size_bytes": 0,
        "quoted_sender": None,
        "quoted_body": None,
        "reactions": [],
        "edited": rng.random() < 0.03,
        "forwarded": rng.random() < 0.05,
        "forwarding_score": rng.randint(1, 7) if rng.random() < 0.05 else 0,
        "starred": rng.random() < 0.02,
        "media_ref": None,
        "poll": None,
        "event": None,
        "location": None,
    }
    if kind == "photo":
        msg["caption"] = "Photo from the weekend" if rng.random() < 0.7 else ""
        msg["body"] = "Photo" if not msg["caption"] else msg["caption"]
        msg["size_bytes"] = rng.randint(80_000, 900_000)
        msg["media_ref"] = {
            "direct_path": f"synth/{seed}/media/{msg_id}.enc",
            "synthetic": True,
            "sha256_hex": hashlib.sha256(msg_id.encode()).hexdigest(),
        }
    elif kind == "video":
        msg["caption"] = "Short clip" if rng.random() < 0.7 else ""
        msg["body"] = "Video" if not msg["caption"] else msg["caption"]
        msg["seconds"] = rng.randint(3, 120)
        msg["size_bytes"] = rng.randint(500_000, 12_000_000)
        msg["media_ref"] = {
            "direct_path": f"synth/{seed}/media/{msg_id}.enc",
            "synthetic": True,
            "sha256_hex": hashlib.sha256(msg_id.encode()).hexdigest(),
        }
    elif kind == "voice":
        msg["body"] = "Voice message"
        msg["seconds"] = rng.randint(2, 90)
        msg["size_bytes"] = rng.randint(10_000, 300_000)
        msg["media_ref"] = {
            "direct_path": f"synth/{seed}/media/{msg_id}.enc",
            "synthetic": True,
            "sha256_hex": hashlib.sha256(msg_id.encode()).hexdigest(),
        }
    elif kind == "document":
        name = rng.choice(DOC_NAMES)
        msg["caption"] = name
        msg["body"] = name
        msg["size_bytes"] = rng.randint(20_000, 4_000_000)
        msg["media_ref"] = {
            "direct_path": f"synth/{seed}/media/{msg_id}.enc",
            "synthetic": True,
            "sha256_hex": hashlib.sha256(msg_id.encode()).hexdigest(),
        }
    elif kind == "sticker":
        msg["body"] = "Sticker"
        msg["size_bytes"] = rng.randint(5_000, 80_000)
        msg["media_ref"] = {
            "direct_path": f"synth/{seed}/media/{msg_id}.enc",
            "synthetic": True,
            "sha256_hex": hashlib.sha256(msg_id.encode()).hexdigest(),
        }
    elif kind == "poll":
        options = rng.sample(
            ["Yes", "No", "Maybe", "Friday", "Saturday", "Next week", "Morning", "Evening"],
            rng.randint(2, 4),
        )
        msg["poll"] = {
            "question": rng.choice(POLL_QUESTIONS),
            "options": [[opt, rng.randint(0, 9)] for opt in options],
            "multiple": rng.random() < 0.2,
        }
        msg["body"] = msg["poll"]["question"]
    elif kind == "event":
        place, _, _ = rng.choice(PLACES)
        msg["event"] = {
            "name": rng.choice(EVENT_NAMES),
            "description": "Everyone is welcome, bring a friend.",
            "start_time": ts + 86_400,
            "end_time": ts + 90_000,
            "location": place,
        }
        msg["body"] = msg["event"]["name"]
    elif kind == "location":
        place, lat, lon = rng.choice(PLACES)
        msg["location"] = {"name": place, "latitude": lat, "longitude": lon}
        msg["body"] = place
    elif kind == "contact":
        msg["body"] = person_name(rng)
    if rng.random() < 0.15:
        msg["reactions"] = [
            {"emoji": rng.choice(EMOJIS), "count": rng.randint(1, 6)}
        ]
    return msg, planted_common, planted_rare


def generate(seed, tier, chat_count, huge_members, out_dir):
    started = time.monotonic()
    rng = random.Random(seed)
    total_messages, default_chats = TIERS[tier]
    chats = chat_count if chat_count is not None else default_chats
    roster, heaviest_jid, huge_jid = make_chats(rng, seed, chats, huge_members)
    heaviest_count = int(total_messages * HEAVIEST_SHARE)
    rest_count = total_messages - heaviest_count
    out_dir.mkdir(parents=True, exist_ok=True)
    chats_path = out_dir / "chats.jsonl"
    messages_path = out_dir / "messages.jsonl"
    manifest_path = out_dir / "manifest.json"

    # Per-chat sender pools (group members, or the single DM peer).
    # Sender JIDs are synthetic 555 numbers, one per sender name.
    sender_jids = {}
    sender_jid_used = set()
    for chat in roster:
        if chat["kind"] == "group":
            pool = chat.get("members") or [person_name(rng) for _ in range(3)]
        elif chat["kind"] == "dm":
            pool = [chat["title"]]
        else:
            pool = [person_name(rng) for _ in range(3)]
        chat["_sender_jid_for"] = {}
        for name in pool:
            if name not in sender_jids:
                sender_jids[name] = dm_jid(rng, sender_jid_used)
            chat["_sender_jid_for"][name] = sender_jids[name]
        chat["_sender_pool"] = pool

    # Message counts per chat: the heaviest chat takes its share,
    # the rest spread evenly with a deterministic remainder.
    counts = {chat["jid"]: 0 for chat in roster}
    counts[heaviest_jid] = heaviest_count
    others = [c for c in roster if c["jid"] != heaviest_jid]
    per_chat, remainder = divmod(rest_count, len(others))
    for i, chat in enumerate(others):
        counts[chat["jid"]] = per_chat + (1 if i < remainder else 0)

    # Probe terms for the search scenario: the common term is
    # planted in 2 percent of text bodies, the rare term in exactly
    # three messages, all inside the heaviest chat so the search
    # scenario has a known answer before it runs.
    common_planted = 0
    rare_planted = 0
    rare_left = 3
    index = 0
    last_by_chat = {}
    with open(chats_path, "w", encoding="utf-8") as handle:
        for chat in roster:
            row = {k: v for k, v in chat.items() if not k.startswith("_")}
            row["timestamp"] = BASE_TS + rng.randint(0, 54_000_000)
            handle.write(json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n")
    with open(messages_path, "w", encoding="utf-8") as handle:
        for chat in roster:
            ts = BASE_TS + rng.randint(0, 1_000_000)
            for _ in range(counts[chat["jid"]]):
                ts += rng.randint(60, 3600)
                want_common = False
                want_rare = False
                if chat["jid"] == heaviest_jid and rare_left > 0 and rng.random() < 0.05:
                    want_rare = True
                elif rng.random() < 0.02:
                    want_common = True
                msg, got_common, got_rare = make_message(
                    rng, seed, index, chat, chat["_sender_pool"], ts,
                    want_common, want_rare,
                )
                if got_rare:
                    rare_left -= 1
                    rare_planted += 1
                if got_common:
                    common_planted += 1
                # Quoted chains: 3 percent of messages quote the
                # previous message in the same chat.
                prev = last_by_chat.get(chat["jid"])
                if prev is not None and rng.random() < 0.03:
                    msg["quoted_sender"] = prev["sender"]
                    msg["quoted_body"] = prev["body"][:120]
                last_by_chat[chat["jid"]] = msg
                handle.write(
                    json.dumps(msg, ensure_ascii=False, separators=(",", ":")) + "\n"
                )
                index += 1
    # Any rare plantings the random walk missed go to the tail of
    # the heaviest chat, so the planted count is exact. Each tail
    # message retries the kind roll until it lands on text (or
    # gives up after 100 tries), so the term is really planted.
    tail_appended = 0
    if rare_left > 0:
        with open(messages_path, "a", encoding="utf-8") as handle:
            for _ in range(rare_left):
                ts += rng.randint(60, 3600)
                heaviest = roster[0]
                for _ in range(100):
                    msg, _, got_rare = make_message(
                        rng, seed, index, heaviest, heaviest["_sender_pool"], ts,
                        False, True,
                    )
                    if got_rare:
                        break
                handle.write(
                    json.dumps(msg, ensure_ascii=False, separators=(",", ":")) + "\n"
                )
                index += 1
                tail_appended += 1
                if got_rare:
                    rare_planted += 1
    build_seconds = time.monotonic() - started
    manifest = {
        "schema_version": SCHEMA_VERSION,
        "generator": "tools/perf/synthgen.py",
        "seed": seed,
        "tier": tier,
        "messages": index,
        "chats": len(roster),
        "heaviest_chat_jid": heaviest_jid,
        "heaviest_chat_messages": counts[heaviest_jid] + tail_appended,
        "huge_group_jid": huge_jid,
        "huge_group_members": huge_members,
        "groups": sum(1 for c in roster if c["kind"] == "group"),
        "channels": sum(1 for c in roster if c["kind"] == "channel"),
        "common_term": COMMON_TERM,
        "common_planted": common_planted,
        "rare_term": RARE_TERM,
        "rare_planted": rare_planted,
        "build_seconds": round(build_seconds, 3),
        "files": {
            "chats.jsonl": {
                "bytes": chats_path.stat().st_size,
                "sha256": sha256_file(chats_path),
                "rows": len(roster),
            },
            "messages.jsonl": {
                "bytes": messages_path.stat().st_size,
                "sha256": sha256_file(messages_path),
                "rows": index,
            },
        },
    }
    manifest_path.write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    return manifest


def verify(out_dir):
    manifest_path = out_dir / "manifest.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    problems = []
    for name, info in manifest["files"].items():
        path = out_dir / name
        if not path.exists():
            problems.append(f"missing {name}")
            continue
        if path.stat().st_size != info["bytes"]:
            problems.append(f"{name}: size mismatch")
        if sha256_file(path) != info["sha256"]:
            problems.append(f"{name}: sha256 mismatch")
        rows = 0
        with open(path, encoding="utf-8") as handle:
            rows = sum(1 for _ in handle)
        if rows != info["rows"]:
            problems.append(f"{name}: row count {rows} != {info['rows']}")
    if manifest["messages"] != manifest["files"]["messages.jsonl"]["rows"]:
        problems.append("manifest message count disagrees with messages.jsonl")
    if manifest["chats"] != manifest["files"]["chats.jsonl"]["rows"]:
        problems.append("manifest chat count disagrees with chats.jsonl")
    return manifest, problems


def main(argv=None):
    parser = argparse.ArgumentParser(
        description="Seeded synthetic dataset generator for whatNext stress tests."
    )
    parser.add_argument("--tier", choices=sorted(TIERS), required=True)
    parser.add_argument("--seed", type=int, default=7)
    parser.add_argument("--chats", type=int, default=None)
    parser.add_argument("--members", type=int, default=2000,
                        help="member count of the huge group")
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--verify", action="store_true",
                        help="verify an existing dataset instead of generating")
    args = parser.parse_args(argv)
    if args.verify:
        manifest, problems = verify(args.out)
        if problems:
            for problem in problems:
                print(f"verify FAILED: {problem}", file=sys.stderr)
            return 1
        print(
            "verify OK: tier={tier} seed={seed} messages={messages} "
            "chats={chats}".format(**manifest)
        )
        return 0
    manifest = generate(args.seed, args.tier, args.chats, args.members, args.out)
    print(json.dumps({
        "tier": manifest["tier"],
        "seed": manifest["seed"],
        "messages": manifest["messages"],
        "chats": manifest["chats"],
        "heaviest_chat_messages": manifest["heaviest_chat_messages"],
        "common_planted": manifest["common_planted"],
        "rare_planted": manifest["rare_planted"],
        "build_seconds": manifest["build_seconds"],
        "bytes": sum(f["bytes"] for f in manifest["files"].values()),
        "out": str(args.out),
    }, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
