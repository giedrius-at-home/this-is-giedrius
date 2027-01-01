in vec3 position;
uniform mat4 viewMatrix, projectionMatrix;
in float e;
uniform float tm;
uniform vec3 eye;
out float a;
void main() {
  vec3 B = vec3(50., 40., 50.), v = vec3(6., -46., 3.);
  vec3 p = mod(position * B + v * tm - eye, B) - B * .5 + eye + v * e * .035;
  vec4 m = viewMatrix * vec4(p, 1.);
  a = (1. - smoothstep(12., 26., -m.z)) * (.3 + .7 * e);
  gl_Position = projectionMatrix * m;
}
