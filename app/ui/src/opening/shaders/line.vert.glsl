in vec3 position;
uniform mat4 viewMatrix, projectionMatrix;
in vec3 a0, b0;
in float sd, q;
uniform float w;
uniform vec2 res;
out float k, s, D;
void main() {
  mat4 m = projectionMatrix * viewMatrix;
  vec4 c = m * vec4(position, 1.), a = m * vec4(a0, 1.), b = m * vec4(b0, 1.);
  vec2 d = b.xy / max(b.w, .01) * res - a.xy / max(a.w, .01) * res;
  d = length(d) > 1e-5 ? normalize(d) : vec2(1., 0.);
  c.xy += vec2(-d.y, d.x) * sd * w / res * c.w;
  k = q;
  s = sd;
  D = c.w;
  gl_Position = c;
}
