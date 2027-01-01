// From light to the screen, with a grain that hides bands.
vec3 done(vec3 c) {
  c = c / (1. + max(0., max(c.r, max(c.g, c.b)) - .82) * .55);
  c = pow(max(c, 0.), vec3(.4545));
  return c + (fract(sin(dot(gl_FragCoord.xy, vec2(12.98, 78.23))) * 43758.5) - .5) / 255.;
}
