in vec3 position;
in vec3 ip, of;
in vec4 ia;
out vec3 p, cc;
void main() {
  float wheat = step(2.5, kind), y = position.y,
        ht = mix(mix(.26, .4, step(.5, kind) * step(kind, 1.5)), .72, wheat) *
             (.55 + .5 * ia.z + .4 * of.z);
  float over = step(ia.x, drawn) * (1. - smoothstep(1.55 * hw, 1.85 * hw,
                                                    (ia.y + (ia.z - .5) * .3) / (1. + .5 * wheat)));
  ht *= (1. - over) * grow;
  ht *= 1. - smoothstep(.35, .6, snowy(ip, vec3(0., 1., 0.)));
  float D = distance(ip, eye);
  ht *= 1. - smoothstep(70., 110., D);
  float wd = (.016 + .008 * wheat) * (1. + D * .05);
  float an = ia.w + of.z * 9.;
  vec3 s = vec3(cos(an), 0., sin(an));
  p = ip + vec3(of.x, 0., of.y) * (1. + ia.z * .4) +
      s * position.x * wd * (1. + wheat * .9 * smoothstep(.55, .75, y) * (1. - over)) +
      vec3(0., y * ht, 0.);
  float gust = .35 + .65 * N(ip.xz * .09 - time * vec2(.9, .35)),
        bend = y * y * ht * (.18 + wind * gust * .75);
  p.xz += vec2(.93, .36) * bend + vec2(sin(time * 3. + ia.z * 40. + of.z * 20.)) * .04 * y * wind;
  p.y -= bend * bend * .35;
  vec3 gr = ground(ip, vec3(0., 1., 0.));
  cc = mix(mix(gr * .7, gr * 1.3 + vec3(.015, .035, .0), y),
           mix(vec3(.3, .17, .05), vec3(.92, .62, .2), smoothstep(0., .8, y)), wheat) *
       (.78 + .25 * ia.z + .25 * of.z) * (1. - wet * .2 * wheat);
  gl_Position = ht < .01 ? vec4(2., 2., 2., 1.) : projectionMatrix * viewMatrix * vec4(p, 1.);
}
