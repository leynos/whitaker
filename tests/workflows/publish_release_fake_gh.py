"""The `gh` fake the publish-script tests install on `PATH`.

The fake is kept apart from the runner so each module stays inside the
repository's file-size limit. It is a complete program: the runner writes it
under a shebang naming the running interpreter, and the publish script invokes
it as `gh`. See ``publish_release_support`` for the state and log contract.
"""

from __future__ import annotations

#: The subcommands that change the release. A test that asserts a guarded
#: failure changed nothing filters the log by this set.
MUTATIONS = frozenset({"create", "upload", "edit", "delete-asset"})

#: The fake's program text, without a shebang.
FAKE_GH_SOURCE = r'''
import base64
import fnmatch
import json
import os
import sys

STATE = os.environ["FAKE_GH_STATE"]
LOG = os.environ["FAKE_GH_LOG"]


def fail(message):
    print(f"fake gh: {message}", file=sys.stderr)
    raise SystemExit(2)


def load():
    with open(STATE, encoding="utf-8") as handle:
        return json.load(handle)


def save(state):
    with open(STATE, "w", encoding="utf-8") as handle:
        json.dump(state, handle, indent=2, sort_keys=True)


def record(kind, argv, **fields):
    entry = {"kind": kind, "argv": argv, **fields}
    with open(LOG, "a", encoding="utf-8") as handle:
        handle.write(json.dumps(entry, sort_keys=True) + "\n")


def read_asset(path):
    """Return the asset's bytes base64-encoded, as a release stores them."""
    try:
        with open(path, "rb") as handle:
            return base64.b64encode(handle.read()).decode("ascii")
    except OSError as error:
        fail(f"cannot read {path}: {error}")


def write_asset(path, content):
    """Write one stored asset's bytes to ``path``."""
    try:
        with open(path, "wb") as handle:
            handle.write(base64.b64decode(content))
    except OSError as error:
        fail(f"cannot write {path}: {error}")


def flag_value(args, flag):
    for index, argument in enumerate(args):
        if argument == flag:
            if index + 1 >= len(args):
                fail(f"{flag} needs a value")
            return args[index + 1]
    return None


def split_flags(args, valued=(), boolean=()):
    """Return (values, positionals) for a small, known flag grammar."""
    values = {}
    positionals = []
    index = 0
    while index < len(args):
        argument = args[index]
        if argument in valued:
            if index + 1 >= len(args):
                fail(f"{argument} needs a value")
            values[argument] = args[index + 1]
            index += 2
        elif argument in boolean or "=" in argument:
            values[argument] = True
            index += 1
        else:
            positionals.append(argument)
            index += 1
    return values, positionals


argv = sys.argv[1:]
if argv[:1] != ["release"]:
    if argv[:1] == ["api"]:
        if os.environ.get("FAKE_GH_API_FAILS") == "true":
            fail("api failure injected")
        record("api", argv)
        print(os.environ["FAKE_GH_TSV"])
        raise SystemExit(0)
    fail(f"unsupported command: {argv}")

if len(argv) < 2:
    fail("release needs a subcommand")
command, args = argv[1], argv[2:]
state = load()

if command == "view":
    if not state["exists"]:
        raise SystemExit(1)
    for name in state["assets"]:
        print(name)
    record("view", argv)
elif command == "create":
    flags, positionals = split_flags(
        args,
        valued=("--title", "--notes", "--target"),
        boolean=("--prerelease", "--latest=false", "--draft"),
    )
    if len(positionals) < 2:
        fail("create needs a tag and at least one asset")
    tag, files = positionals[0], positionals[1:]
    if state["exists"]:
        fail(f"release {tag} already exists")
    assets = {os.path.basename(path): read_asset(path) for path in files}
    state = {
        "exists": True,
        "title": flags.get("--title", ""),
        "notes": flags.get("--notes", ""),
        "assets": assets,
    }
    save(state)
    record(
        "create",
        argv,
        target=flags.get("--target"),
        assets=[os.path.basename(path) for path in files],
        title=flags.get("--title"),
    )
elif command == "upload":
    flags, positionals = split_flags(args, boolean=("--clobber",))
    if len(positionals) < 2:
        fail("upload needs a tag and at least one asset")
    tag, files = positionals[0], positionals[1:]
    if not state["exists"]:
        fail(f"release {tag} does not exist")
    clobber = bool(flags.get("--clobber"))
    names = [os.path.basename(path) for path in files]
    if not clobber:
        for name in names:
            if name in state["assets"]:
                fail(f"asset {name} already exists; rerun with --clobber")
    for path, name in zip(files, names, strict=True):
        content = read_asset(path)
        if clobber:
            state["assets"].pop(name, None)
        state["assets"][name] = content
    save(state)
    record("upload", argv, clobber=clobber, assets=names)
elif command == "delete-asset":
    if len(args) < 2:
        fail("delete-asset needs a tag and an asset name")
    tag, name = args[0], args[1]
    if not state["exists"] or name not in state["assets"]:
        fail(f"asset {name} is not on release {tag}")
    del state["assets"][name]
    save(state)
    record("delete-asset", argv, asset=name)
elif command == "download":
    flags, positionals = split_flags(
        args, valued=("--pattern", "--dir"), boolean=("--clobber",)
    )
    tag = positionals[0] if positionals else ""
    if os.environ.get("FAKE_GH_DOWNLOAD_FAILS") == "true":
        fail("download failure injected")
    if not state["exists"]:
        fail(f"release {tag} does not exist")
    pattern = flags.get("--pattern", "*")
    directory = flags.get("--dir", ".")
    omitted = set(os.environ.get("FAKE_GH_OMIT", "").split())
    extras = json.loads(os.environ.get("FAKE_GH_EXTRA_MANIFESTS", "{}"))
    for name, content in {**state["assets"], **extras}.items():
        if name in omitted or not fnmatch.fnmatch(name, pattern):
            continue
        write_asset(os.path.join(directory, name), content)
    record("download", argv)
elif command == "edit":
    flags, positionals = split_flags(args, valued=("--title", "--notes"))
    tag = positionals[0] if positionals else ""
    if not state["exists"]:
        fail(f"release {tag} does not exist")
    state["title"] = flags.get("--title", state.get("title", ""))
    state["notes"] = flags.get("--notes", state.get("notes", ""))
    save(state)
    record("edit", argv)
else:
    fail(f"unsupported release subcommand: {command}")
'''
