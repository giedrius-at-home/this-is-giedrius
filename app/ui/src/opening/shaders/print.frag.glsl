in vec3 p, U, Bt, q;
void main() {
  if (q.y > drawn) {
    discard;
  }
  float A = amp(), v = q.y * len / A, s = q.x, m, m1, W = q.z, age = (drawn - q.y) * len;
  float R = abs(s) + (N(vec2(v * 1.1, s * 2.)) - .5) * .3,
        al = (1. - smoothstep(.72, .96, R)) * smoothstep(0., .5 * A, age);
  if (al < .01) {
    discard;
  }
  float h = relief(s, v, m), e = .012, hs = (relief(s + e, v, m1) - h) / e * A / W,
        hv = (relief(s, v + .03, m1) - h) / .03;
  vec3 up = normalize(U), B = normalize(Bt), Tn = cross(up, B),
       n = normalize(up - B * hs + Tn * hv);
  if (kind > 2.5) {
    n = normalize(n * .55 + vec3(L.x * .6, 1., L.z * .6) * (1. - top));
  }
  vec3 c;
  float ao = 1., wt = wet, sn = snowy(p, up);
  if (kind < .5) {
    ao = mix(1., .5, m * (1. - fill));
    c = mix(vec3(.86, .89, .95), vec3(.5, .66, .9), m * .75 * (1. - fill * .6));
    float band = (1. - smoothstep(.5, .78, abs(s)));
    c = mix(c, c * mix(vec3(.3, .46, .78), vec3(.1, .2, .46), m), top * band);
  } else if (kind < 1.5) {
    float k = Fb(vec2(s * 16., v * 5.));
    c = mix(vec3(.075, .038, .02), vec3(.27, .16, .085), clamp(m * .75 + k * .55 - .15, 0., 1.));
    ao = mix(.42, 1., smoothstep(.02, .4, h));
    c *= mix(1., .72, top);
  } else if (kind < 2.5) {
    c = mix(vec3(.07, .045, .025), vec3(.17, .11, .06), Fb(vec2(s * 15., v * 6.)));
    ao = mix(.55, 1., smoothstep(.0, .3, h));
    c = mix(c, vec3(.05, .17, .04), top * .8);
  } else {
    float st = N(vec2(s * 60. + N(vec2(s * 9., v * 3.)) * 6., v * 1.1)),
          s2 = N(vec2(s * 22. - v * 3., v * 9.));
    c = mix(vec3(.34, .21, .09), vec3(1., .8, .42),
            smoothstep(.35, .75, st * .7 + s2 * .4 + m * .15));
    ao = mix(.6, 1., smoothstep(.18, .32, h));
    c = mix(c, c * vec3(.42, .3, .2), top);
  }
  if (kind > .5) {
    c *= 1. - wt * .42;
    c = mix(c, vec3(.84, .87, .93), sn * smoothstep(.55, .95, n.y) * .85);
  }
  c = shade(c, n, p, ao);
  // Rain stands in the low places and shows the sky.
  if (wt > 0. && kind > .5) {
    vec3 V = normalize(p - eye);
    float low = 1. - smoothstep(.06, .17, h);
    vec3 nn = normalize(mix(n, up, low * .95)), rf = reflect(V, nn);
    rf.y = abs(rf.y);
    float fr = .06 + .94 * pow(1. - max(dot(nn, -V), 0.), 4.);
    c = mix(c, done(air(rf)) * .0 + air(rf), wt * fr * mix(.25, .95, low) * (1. - top));
  }
  colour = vec4(done(c), al);
}
