pub const HELP: &str = "jejeg: watches your posture through the webcam. Nothing is sent anywhere,
and nothing is recorded unless you run `jejeg record`.

  jejeg              open the screen: live posture, summary and settings
  jejeg window       the same in a window
  jejeg run          watch in the background only: tray icon and reminders
  jejeg stop         stop watching
  jejeg calibrate    sit straight for 8 seconds; this becomes your straight position
  jejeg stats        the last 7 days
  jejeg config       where the settings are, and what they are now
  jejeg cameras [N]  list the webcams, or choose number N
  jejeg autostart    show whether it starts at login; add on or off to change it
  jejeg install      add the `jejeg` command and an app menu entry; run it again to update
  jejeg uninstall    remove those; settings and statistics stay

For testing (these use the webcam themselves, so `jejeg stop` first):
  jejeg record       save webcam video for testing (3 minutes, on this PC only)
  jejeg replay FILE  run a recording: the first time saves the answers, later runs compare with them
  jejeg bench        detection speed and memory, without the camera

  --fps N            checks per second (default 5; with --line it depends on how much you move; 15 for record)
  --auto             replay: use the automatic pace of --line
  --half             replay: shrink the video to 320x240 first
  --blink            also count blinks (uses more CPU and memory)
  --sample ON/EVERY  count blinks for ON of every EVERY seconds, e.g. 60/300 (much lighter)
  --line             one line of numbers instead of the picture (lightest)
  --picture          your face as an outline, next to where it was at calibration
  --save             replay: make this run the new base
  --seconds N        stop after N seconds
  --device PATH      camera, instead of the one in the settings";
