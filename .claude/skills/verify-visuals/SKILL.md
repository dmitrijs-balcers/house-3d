---
name: verify-visuals
description: Check what House 3D draws and how it reacts to the mouse, using off-screen pictures, simulated clicks and a flicker test. Use after any change to rendering, materials, textures, models, lighting, the camera, the HUD, panels, houses or lands, before committing such a change, and when asked whether the app looks right.
---

# Verify visuals

Repeat these steps until everything is clean.

## 1. Run

    scripts/visual.sh check

While working, name only the checks that your change can affect: `scripts/visual.sh check widget-help click-help`. `scripts/visual.sh list` shows all names. Run everything, without names, once at the end before the commit, because `click-every-control` runs only then. Repeat the full run only if you changed something after it.

A full run takes about 140 seconds once built, and longer when it has to build first or wait. Give the command a limit of 10 minutes, or run it in the background. The script lets one run draw at a time on this Mac, so do not wrap it in a lock of your own. Its second to last line says how long it built, waited and drew.

The checks called `wander-PLACE-SEED` walk through the app: each takes 150 random steps, by day or, as `wander-PLACE-night-SEED`, with the lamps on, then turns everything off, undoes every edit of the land and expects the picture from the start. The same seed always takes the same steps. Any other seed works too, without a change to the code:

    scripts/visual.sh check wander-askersund-11 wander-maja-80-12 wander-turaida-13 wander-baltezers-14

Scenes with `Subject::House` hide the interface, so that a new button changes only the scenes with `Subject::Interface`. Give a new view of a house or land the first, and a new panel, menu or button the second.

## 2. Look

Open the pictures with the Read tool. Passing is not enough: the comparison cannot tell that an approved picture was wrong, or that a new scene shows the wrong thing.

- For each failure, open the file named in the message. In `target/visual/diff`, changed pixels are red. Compare `target/visual/actual/NAME.png` with `visual/references/NAME.png`.
- For each scene your change should affect, open `target/visual/actual/NAME.png` even if it passed. Check that the scene shows what its name says, and look for overlapping or cut text, missing parts, wrong textures and wrong shadows.

| Message | Meaning |
| --- | --- |
| `pixels differ from the reference` | The picture changed. Decide whether the change was intended. |
| `no approved reference picture` | A new scene. Show it to the user. |
| `the frame is blank` | Nothing is drawn between the bars. |
| `Path not found`, `was never loaded` | An asset is missing. |
| `did not change`, `selected` | A click or hover did not do its job. |
| `pixels flash in frame` | Something flickers. `target/visual/failed` has the frames before, during and after. |
| `no test clicks` | A control without a test. Add one to `src/visual_check/interactions.rs`. |
| `never came to rest` | The app keeps drawing or loading. |
| `pixels differ from the start after everything was turned off` | A walk left something behind that can be seen, such as a hidden part. `target/visual/diff` shows where. |
| `are still ... after Escape and without overlays` | A walk left entities of this type behind, though nothing is selected and no installation is on any more. |
| `the camera is at` | A step gave the camera a place that is not a number. |
| `the app panicked` | A step stopped the app. `target/visual/log.txt` has the reason. |

When a walk fails, its message ends with the seed and the steps so far, and `target/visual/failed/NAME.png` shows the app at that moment. Run the same name again to repeat it. The last steps are not always the cause, because a fault may show only at the end.

`target/visual/log.txt` has the output of the app.

After a run, list `/Library/Logs/DiagnosticReports/gpuEvent-*`. A new file means that the GPU locked up: stop drawing and tell the user, because more runs can crash the Mac.

## 3. Fix

Fix the cause in the app. Do not raise a tolerance, remove a scene or weaken a test to make a check pass. If a check itself is wrong, say so and explain why. Then return to step 1.

## 4. Approve intended changes

When the only failures left are changes the user wanted, show the user the new pictures, with the old ones beside them, and ask. Only after they agree:

    scripts/visual.sh approve NAME...

Always pass names. Then run everything once more, and commit the new references together with the change that caused them.

## 5. Report

Say what ran, which pictures you opened, what you fixed, and anything that still looks wrong. Commit only if everything passed and the user asked for a commit.
