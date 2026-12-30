; night bus -- 132 bpm, drag a knob and watch the numbers
(score "night bus"
  :tempo 132
  :swing 54

  (track kick
    :instrument 'kick
    :drive 3.0
    :steps "X . . x . . X . . . X . x . . .")

  (track snare
    :instrument 'snare
    :gain 0.7
    :steps ". . . . X . . o . . . . X . o .")

  (track hat
    :instrument 'hat
    :level 0.80
    :steps "x o x o x o x o x o x o x o x x")

  (track bass
    :instrument 'synth
    :wave 'saw
    :cutoff 0.62
    :reso 0.35
    :steps "X . x . . x . . X . . x . . x .")

  (mix
    :duck '(bass kick)
    :gain 0.9))
