in vec3 position;
out vec3 q;
void main() {
  q = position;
  gl_Position = projectionMatrix * viewMatrix * vec4(position + eye, 1.);
}
