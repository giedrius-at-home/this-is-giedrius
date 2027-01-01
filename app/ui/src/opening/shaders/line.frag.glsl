uniform vec3 col;
uniform float al, draw, run, far;
in float k, s, D;
void main() {
  if (k > draw) {
    discard;
  }
  float a = al * (1. - smoothstep(.55, 1., abs(s))) * exp(-pow(D / far, 2.)) *
            smoothstep(0., .04, k) * smoothstep(0., .04, 1. - k);
  float h = run < 0. ? 0. : exp(-pow((k - run) * 16., 2.));
  colour = vec4(pow(mix(col, vec3(1.), h * .75), vec3(.4545)), a * (run < 0. ? 1. : .5 + h));
}
