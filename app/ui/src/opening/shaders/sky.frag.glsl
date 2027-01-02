in vec3 q;
float hs(vec3 a) {
  return fract(sin(dot(a, vec3(12.9, 78.2, 37.7))) * 43758.5);
}
float vn(vec2 a) {
  vec2 i = floor(a), f = fract(a);
  f = f * f * (3. - 2. * f);
  return mix(mix(hs(i.xyx), hs((i + vec2(1, 0)).xyx), f.x),
             mix(hs((i + vec2(0, 1)).xyx), hs((i + vec2(1, 1)).xyx), f.x), f.y);
}
void main() {
  vec3 d = normalize(q);
  vec3 c = air(d);
  if (cl > 0. && d.y > 0.) {
    vec2 w = d.xz / (d.y + .16) * 1.3 + time * .02;
    float k = vn(w) * .5 + vn(w * 2.1 + 3.) * .28 + vn(w * 4.4) * .15 + vn(w * 9.) * .07;
    k = smoothstep(.72 - cl * .55, .95 - cl * .3, k) * smoothstep(.02, .2, d.y) * .8;
    c = mix(c, (hor * .75 + amb * .5 + sun * .12) * (1.1 - k * .35), k);
  }
  float s = dot(d, normalize(L));
  c += sun * smoothstep(.99935, .99965, s) * 3. * disc;
  vec3 g = d * 150., i = floor(g);
  float k = hs(i);
  if (k > .9965) {
    float b = length(fract(g) - .5);
    c += vec3(.8, .9, 1.) * star * smoothstep(.32, .0, b) * (k - .9965) * 260. *
         smoothstep(.02, .25, d.y);
  }
  colour = vec4(done(c), 1.);
}
