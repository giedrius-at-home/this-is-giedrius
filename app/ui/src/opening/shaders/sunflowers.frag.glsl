in vec3 p, cc, n;
void main() {
  vec3 m = normalize(n);
  if (!gl_FrontFacing) {
    m.y = abs(m.y);
  }
  vec3 c = shade(cc, normalize(m + vec3(0., .55, 0.)), p, 1.);
  c += cc * sun * .22 * pow(max(dot(normalize(p - eye), normalize(L)), 0.), 2.);
  colour = vec4(done(c), 1.);
}
