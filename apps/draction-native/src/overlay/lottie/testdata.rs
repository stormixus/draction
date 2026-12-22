//! The tiny test Lottie animation, shared by the unit tests and the flicker
//! check (both need a known animation without shipping a real asset).
//!
//! A 60x60, 30 fps, 60-frame clip: a 24x24 red square at 50% fill opacity
//! sliding from x=20 to x=40, plus two markers ("start" at frame 10, "end" at
//! frame 40). It renders in microseconds and exercises markers, duration,
//! straight alpha, transparency and motion.

/// The generated test animation (Lottie JSON).
pub const TEST_LOTTIE: &str = r#"{
  "v": "5.7.4", "fr": 30, "ip": 0, "op": 60, "w": 60, "h": 60, "nm": "probe",
  "markers": [
    {"tm": 10, "cm": "start", "dr": 10},
    {"tm": 40, "cm": "end", "dr": 10}
  ],
  "layers": [
    {
      "ddd": 0, "ind": 1, "ty": 4, "nm": "sq", "sr": 1,
      "ks": {
        "o": {"a": 0, "k": 100},
        "r": {"a": 0, "k": 0},
        "p": {"a": 1, "k": [
          {"t": 0, "s": [20, 30, 0]},
          {"t": 59, "s": [40, 30, 0]}
        ]},
        "a": {"a": 0, "k": [0, 0, 0]},
        "s": {"a": 0, "k": [100, 100, 100]}
      },
      "ao": 0,
      "shapes": [
        {"ty": "gr", "nm": "g", "it": [
          {"ty": "rc", "nm": "rc", "d": 1, "s": {"a": 0, "k": [24, 24]}, "p": {"a": 0, "k": [0, 0]}, "r": {"a": 0, "k": 0}},
          {"ty": "fl", "nm": "fl", "c": {"a": 0, "k": [0.9, 0.1, 0.1, 1]}, "o": {"a": 0, "k": 50}},
          {"ty": "tr", "p": {"a": 0, "k": [0, 0]}, "a": {"a": 0, "k": [0, 0]}, "s": {"a": 0, "k": [100, 100]}, "r": {"a": 0, "k": 0}, "o": {"a": 0, "k": 100}}
        ]}
      ],
      "ip": 0, "op": 60, "st": 0, "bm": 0
    }
  ]
}"#;