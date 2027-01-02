in vec3 p, cc;
void main() {
  colour = vec4(done(shade(cc, normalize(vec3(L.x * .6, 1., L.z * .6)), p, 1.)), 1.);
}
