"""Run the bounded month evaluation as an isolated downstream consumer."""
import argparse
import shutil
import subprocess
import sys

from consumer import HERE, ROOT, cargo, project, target_dir


def replay(options):
    target = target_dir()
    with project(target, "calendar-evaluation", {"calendar-evaluation": "calendar.rs"},
                 ["default"]) as work:
        shutil.copyfile(HERE / "calendar.rs", work / "calendar.rs")
        print(cargo(work, "test", "--", "--nocapture"))
        if options.windows or options.open:
            cargo(work, "build")
            exe = target / "debug/calendar-evaluation"
            if sys.platform == "win32":
                exe = exe.with_suffix(".exe")
            if options.windows:
                subprocess.run(["powershell", "-NoProfile", "-File",
                                HERE / "calendar_uia.ps1", exe], cwd=ROOT, check=True)
            if options.open:
                subprocess.run([exe], cwd=ROOT, check=True)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--windows", action="store_true", help="run the Windows UI Automation probe")
    parser.add_argument("--open", action="store_true", help="open the prototype for a manual reader pass")
    replay(parser.parse_args())
