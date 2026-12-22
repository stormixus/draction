# Face Fix Summary

## Files Changed
- scripts/draky_v2/face.py (+53 lines)
- scripts/draky_v2/poses.py (+6 lines)  
- scripts/build_draky_v2_lottie.py (+9 lines)

## Fixed
- Closed eyes: Teal lids cover eye area when closed (eat, sleep, burp, idle_blink, wake). Happy arc lashes for eat/burp, downward arc for sleep/blink. No black slivers.
- Normal mouth: Small smiling line with two white front teeth and dark outline (idle, hover, wake). No black triangle.
- Open mouth: Dark-red maw with tongue and teeth preserved (eat, burp, open_mouth).

## Still Wrong
- fail_shake: arm_left rotation difference 33.25° (outside task scope)

## Numbers
- 3 files, 65 insertions, 3 deletions
- 196 KiB (under 300 KB limit)
- 8 required markers + 3 extra, all render successfully