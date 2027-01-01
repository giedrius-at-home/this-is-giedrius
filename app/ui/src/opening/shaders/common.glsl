// What every drawn thing shares: the hour, the weather, the season, and how
// land, air and light look in them. Filled from `Look` in ../gl.rs.
uniform mat4 viewMatrix, projectionMatrix;
uniform vec3 hor, zen, sun, amb, L, eye, glowC;
uniform float star, mist, fog, glow, paper, time, disc, snowL, cl, thick;
uniform vec3 lo, hi, rock;
uniform vec4 lamp;
uniform float drawn, top, hw, kind, wet, wind, dust, spark, fill, len, grow;
vec3 air(vec3 d) {
  float y = max(d.y, 0.);
  vec3 c = mix(hor, zen, pow(smoothstep(0., .62, y), .72));
  float s = max(dot(d, normalize(L)), 0.);
  c += sun * (pow(s, 7.) * .22 + pow(s, 48.) * .34);
  return c;
}
float h1(vec2 a) {
  vec3 q = fract(vec3(a.xyx) * .1031);
  q += dot(q, q.yzx + 33.33);
  return fract((q.x + q.y) * q.z);
}
float N(vec2 a) {
  vec2 i = floor(a), f = fract(a);
  f = f * f * (3. - 2. * f);
  return mix(mix(h1(i), h1(i + vec2(1, 0)), f.x), mix(h1(i + vec2(0, 1)), h1(i + vec2(1, 1)), f.x),
             f.y);
}
float Fb(vec2 a) {
  return N(a) * .5 + N(a * 2.07 + 3.1) * .27 + N(a * 4.3 + 7.7) * .15 + N(a * 8.9) * .08;
}
float patch1(vec3 p) {
  return sin(p.x * .19 + sin(p.z * .13) * 2.) * sin(p.z * .17 + sin(p.x * .11) * 2.) +
         .5 * sin(p.x * .53 + p.z * .31) * sin(p.z * .47 - p.x * .2);
}
float snowy(vec3 p, vec3 n) {
  return max(smoothstep(snowL - 2., snowL + 4., p.y + patch1(p) * 3.),
             dust * smoothstep(.55, .9, n.y + patch1(p) * .12));
}
vec3 ground(vec3 p, vec3 n) {
  float z = patch1(p);
  vec3 g = mix(lo, hi, smoothstep(-1., 10., p.y + z * 3.));
  g = mix(rock, g, smoothstep(.45, .82, n.y));
  g *= (1. + z * .09) * (1. - wet * .38);
  g = mix(g, vec3(.84, .87, .93), snowy(p, n));
  return mix(g, vec3(.8, .82, .78), paper * (snowL < 0. ? 0. : .42));
}
vec3 shade(vec3 alb, vec3 n, vec3 p, float ao) {
  vec3 v = p - eye;
  float D = length(v);
  v /= D;
  float di = max(dot(n, normalize(L)), 0.);
  vec3 c = alb * (sun * di * .95 * mix(1., ao, .6) + amb * (.42 + .58 * n.y) * ao);
  c += alb * vec3(1., .82, .55) * 1.5 * lamp.w * exp(-pow(distance(p, lamp.xyz) / 7., 2.)) *
       max(.12, dot(n, normalize(lamp.xyz + vec3(0., 1.6, 0.) - p))) * ao;
  vec3 f = air(vec3(v.x, max(v.y, .015), v.z));
  float fo = (1. - exp(-pow(D / thick, 1.7))) * fog,
        mi = mist * exp(-max(p.y - 1., 0.) * .2) * smoothstep(12., 110., D) * .75;
  return mix(c, f, clamp(fo + mi * (1. - fo), 0., 1.));
}
