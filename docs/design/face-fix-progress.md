# Face Fix Progress

## Modified Files
- `scripts/draky_v2/face.py` (+53 lines): Added closed-eye lids and smile mouth
- `scripts/draky_v2/poses.py` (+6 lines): Added EYE_CLOSED_LID_O track
- `scripts/build_draky_v2_lottie.py` (+9 lines): Integrated lids and smile into build

## Fixed Issues

### 1. Closed Eyes (eat, sleep, burp, idle_blink, wake)
- **Problem**: Black slivers or crumbs beside or through the eye when closed
- **Fix**: Added teal lid covering the eye area, visible only when eyes are closed
- **Implementation**: 
  - `get_closed_lid()` creates lid shapes covering left and right eye areas
  - `EYE_CLOSED_LID_O` track makes lids visible when `EYE_OPEN_O` is 0
  - Lash lines (happy arc for eat/burp, downward arc for sleep/blink) drawn on top

### 2. Normal Mouth (idle, hover, wake)
- **Problem**: Black triangle shape in normal mouth
- **Fix**: Replaced with small smiling line and two white front teeth
- **Implementation**:
  - `get_smile()` creates cubic bezier smile curve with ink stroke
  - Two elliptical teeth positioned symmetrically
  - White fill with thin ink outline matching draky-v2-preview.png

### 3. Open Mouth (eat, burp, open_mouth)
- **Preserved**: Dark-red maw with tongue and teeth, crossfaded against smile

## Verification
- Build: ✓ Success (196 KiB, under 300 KB limit)
- Check script: ✓ Passes with 1 warning (fail_shake arm rotation, outside task scope)
- Render: ✓ All 11 markers rendered successfully (1024x1408 sheet)
- JSON structure: ✓ Verified lids and smile groups with correct opacity tracks

## Still Wrong
- fail_shake marker: arm_left rotation difference of 33.25 degrees (not in task scope)

## Numbers
- Files changed: 3
- Lines added: 65
- Lines removed: 3
- File size: 196 KiB
- Markers: 8 required + 3 extra (idle_blink, idle_look, idle_tail)