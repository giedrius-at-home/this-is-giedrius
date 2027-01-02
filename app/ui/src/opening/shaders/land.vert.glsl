in vec3 position;
in vec3 normal;
in float dst;
out vec3 p, nn;
out float d;
void main() {
  p = position;
  nn = normal;
  d = dst;
  gl_Position = projectionMatrix * viewMatrix * vec4(p, 1.);
}
