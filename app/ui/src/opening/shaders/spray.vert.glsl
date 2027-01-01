in vec3 position;
uniform mat4 viewMatrix, projectionMatrix;
in float f;
uniform float px;
out float a;
void main() {
  a = f;
  vec4 m = viewMatrix * vec4(position, 1.);
  gl_PointSize = px * (.6 + .6 * (1. - f)) / max(-m.z, 1.);
  gl_Position = projectionMatrix * m;
}
