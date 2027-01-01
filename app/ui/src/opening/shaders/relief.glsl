// The print: a strip of land with its own relief, worked as the season works it.
float relief(float s, float v, out float m) {
  float E = 1. - smoothstep(.74, 1., abs(s) + (N(vec2(v * 1.1, s * 2.)) - .5) * .3), h = 0.;
  m = 0.;
  if (kind <
      .5) { // two skis: pressed grooves, a sharp lip, and snow pushed to the outside of each turn
    float w = v * .27, c = sin(w) * .2 + sin(w * .37 + 1.) * .05, t = -sin(w), soft = 1. - fill;
    for (int i = 0; i < 2; i++) {
      float g = i == 0 ? -1. : 1., x = (s - c - g * .2) * 1.9, a = abs(x),
            d = 1. - smoothstep(.1, .17, a), out1 = max(g * t, 0.);
      m = max(m, d);
      h -= d * (.2 + .1 * out1) * soft;
      h += exp(-pow((a - .22) / .06, 2.)) * .07 * soft;
      h += d * (N(vec2(s * 70., v * .7)) - .5) * .035 * soft;
    }
    float o = (s - c) * (t > 0. ? 1. : -1.),
          b = exp(-pow((o - .5) / .12, 2.)) * abs(t) + .35 * exp(-pow((o + .5) / .1, 2.));
    h += b * (.12 + .34 * Fb(vec2(v * 1.5, s * 7.))) * soft;
    float cr = N(vec2(v * 4.6, s * 9.));
    h += cr * cr * cr * cr * .24 * b * soft;
    h += .19 + Fb(vec2(v * .8, s * 3.)) * .07;
  } else if (kind < 1.5) { // the plough: five slices turned over, clods on top
    float x = s * 2.9 + .5 + (N(vec2(v * .5, 3.)) - .5) * .16, p = fract(x),
          r = smoothstep(0., .5, p) * (1. - smoothstep(.62, 1., p));
    m = r;
    h = .06 + r * .36;
    float k = Fb(vec2(s * 7. + floor(x) * 9., v * 1.9));
    h += (k - .4) * .34 * (.4 + r);
    float q = N(vec2(s * 13., v * 3.6));
    h += q * q * q * .2;
  } else if (kind < 2.5) {
    float r = .5 + .5 * cos(s * 9.9);
    m = r;
    h = .05 + r * .14 + Fb(vec2(s * 9., v * 2.4)) * .16;
  } else {
    float r = .5 + .5 * cos(s * 22.);
    m = r;
    h = .2 + r * .05 + Fb(vec2(s * 8., v * 1.4)) * .1;
  }
  return h * E - .05 * (1. - E);
}
float halfW(float pr) {
  return mix(1.9 * hw * (1. + .35 * step(2.5, kind)), pr * 9.2, top);
}
float amp() {
  return mix(hw, 4.6, top);
}
