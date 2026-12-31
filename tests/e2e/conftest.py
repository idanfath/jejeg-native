import os
import pathlib
import shutil
import subprocess
import tempfile

import pytest

from world import World

HERE = pathlib.Path(__file__).parent


@pytest.fixture(scope="session")
def programs():
    folder = pathlib.Path(os.environ["JEJEG_PROGRAMS"])
    assert (folder / "jejeg").exists() and (folder / "jejeg-app").exists()
    return folder


@pytest.fixture(scope="session")
def webcam(tmp_path_factory):
    library = tmp_path_factory.mktemp("webcam") / "webcam.so"
    subprocess.run(["cc", "-shared", "-fPIC", "-O2", "-Wall", "-Werror", "-o", library, HERE / "webcam.c", "-ldl"], check=True)
    yield library
    shutil.rmtree(pathlib.Path(tempfile.gettempdir()) / f"jejeg-frames-{os.getuid()}-{os.getpid()}", ignore_errors=True)


@pytest.fixture
def make_world(programs, webcam):
    worlds = []

    def make(config="", **options):
        worlds.append(World(options.pop("programs", programs), webcam, config, **options))
        return worlds[-1]

    yield make
    for world in worlds:
        world.close()


@pytest.fixture
def world(make_world):
    return make_world("slouch_after = 5\nblink = off")
