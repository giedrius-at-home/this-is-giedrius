in vec3 p, nn;
in float d;
void main() {
  vec3 n = normalize(nn), v = p - eye;
  float D = length(v);
  v /= D;
  vec3 l = normalize(L);
  float di = max(dot(n, l), 0.), rim = pow(1. - max(dot(n, -v), 0.), 3.);
  if (D < 90.) {
    vec2 q = p.xz * (snowL < 0. ? vec2(.9, 1.7) : vec2(2.1));
    float a = Fb(q), am = (1. - smoothstep(25., 90., D)) * (snowL < 0. ? .16 : .5);
    n = normalize(n + vec3(a - Fb(q + vec2(.12, 0.)), 0., a - Fb(q + vec2(0., .12))) * am * 4.);
    di = max(dot(n, l), 0.);
  }
  vec3 snow = ground(p, n);
  vec3 c = snow * (sun * di * .95 + amb * (.42 + .58 * n.y));
  c += amb * rim * .18;
  // Contour lines on the mountain: one per level.
  float r = distance(p.xz, vec2(97., 20.)), m = exp(-pow(r / 52., 4.)), h = p.y / 3.,
        a = abs(fract(h - .5) - .5) / max(fwidth(h), 1e-4);
  float ln = (1. - smoothstep(.6, 1.7, a)) * m * smoothstep(3., 6., p.y);
  c = mix(c, vec3(.0, .22, .62), ln * mix(.85, .3, paper) * (1. - star));
  // The road lights the snow beside it.
  c += glowC * glow * (exp(-d * .42) * .5 + exp(-d * .1) * .1);
  c += snow * vec3(1., .82, .55) * 1.5 * lamp.w * exp(-pow(distance(p, lamp.xyz) / 7., 2.)) *
       max(.12, dot(n, normalize(lamp.xyz + vec3(0., 1.6, 0.) - p)));
  // Crystals that catch the sun as we pass.
  if (spark > 0. && D < 60.) {
    vec2 gi = floor(p.xz * 9.);
    float h = h1(gi);
    c += (sun + lamp.w * .5) * spark * step(.985, h) *
         smoothstep(.22, .05, length(fract(p.xz * 9.) - .3 - .4 * vec2(h1(gi + 7.), h1(gi + 3.)))) *
         pow(.5 + .5 * sin(h * 900. + dot(eye, vec3(1.7, 1.1, 2.3))), 16.) * exp(-D / 22.) * 2.5;
  }
  vec3 f = air(vec3(v.x, max(v.y, .015), v.z));
  float fo = (1. - exp(-pow(D / thick, 1.7))) * fog;
  float mi = mist * exp(-max(p.y - 1., 0.) * .2) * smoothstep(12., 110., D) * .75;
  c = mix(c, f, clamp(fo + mi * (1. - fo), 0., 1.));
  colour = vec4(done(c), 1.);
}
