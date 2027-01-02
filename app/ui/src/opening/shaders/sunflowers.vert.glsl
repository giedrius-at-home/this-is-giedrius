in vec3 position;
in vec3 normal;
in vec3 ip;
in vec4 ib;
in vec2 iq;
in float pt;
out vec3 p, cc, n;
void main() {
  float W = halfW(iq.y), A = amp(), age = (drawn - ib.w) * len / A - iq.x * 1.2,
        g = clamp(age / 3., 0., 1.);
  g = 1. - pow(1. - g, 3.);
  g *= 1. + .14 * sin(g * 3.14);
  float sc = g * (.95 + .45 * iq.x) * mix(1.75 * max(hw, .75), 5.2, top), a = iq.x * 44.;
  vec3 q = position;
  n = normal;
  mat2 R = mat2(cos(a), sin(a), -sin(a), cos(a));
  if (pt > .3) {
    float op = mix(.3, 1., smoothstep(.45, 1., g)) * mix(1., .86, wet);
    if (pt > .6) {
      q.xz *= op;
      q.y += (1. - op) * .12;
    }
    q.xz = R * q.xz;
    n.xz = R * n.xz;
    vec3 z = normalize(mix(vec3(L.x + (iq.x - .5) * .5, .55, L.z + (iq.x - .5) * .3),
                           vec3(.0, 1., .25), top)),
         x = normalize(cross(vec3(0., 1., .01), z)), y = cross(z, x);
    z = normalize(z - vec3(0., wet * .5 * (1. - top), 0.));
    q = x * q.x + z * q.y + y * q.z + vec3(0., .88, 0.) + z * .03;
    n = x * n.x + z * n.y + y * n.z;
  } else {
    q.xz = R * q.xz;
    n.xz = R * n.xz;
  }
  float gust = .35 + .65 * N(ip.xz * .09 - time * vec2(.9, .35)),
        bd = q.y * q.y * (.05 + wind * gust * .3);
  q.xz += vec2(.93, .36) * bd;
  q.y -= bd * bd * .4;
  p = ip + vec3(ib.x, 0., ib.y) * ib.z * W + q * sc;
  p.y += .1 * A + top * (10. + ib.w * 5.);
  cc = pt < .3 ? vec3(.09, .24, .05) * (.55 + q.y)
       : pt < .6
           ? mix(vec3(.05, .022, .01), vec3(.2, .09, .025), (pt - .4) / .15)
           : mix(vec3(.9, .42, .01), vec3(1.1, .82, .05), (pt - .7) / .3) * (.85 + .25 * iq.x);
  cc = mix(cc, vec3(.86, .89, .95), dust * step(.8, pt) * (.15 + .45 * smoothstep(.5, .9, iq.x)));
  gl_Position = g <= 0. ? vec4(2., 2., 2., 1.) : projectionMatrix * viewMatrix * vec4(p, 1.);
}
