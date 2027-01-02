in vec3 position;
in vec2 b;
in vec3 up, sk;
out vec3 p, U, Bt;
out vec3 q;
void main() {
  float W = halfW(sk.z), A = amp(), m, v = sk.y * len / A,
        g = smoothstep(drawn, drawn - .9 * A / len, sk.y);
  float h = relief(sk.x, v, m) * A * g;
  p = position + vec3(b.x, 0., b.y) * sk.x * W;
  p.y += h + .03 + .28 * step(2.5, kind) + top * (9. + sk.y * 5.);
  U = mix(up, vec3(0., 1., 0.), top);
  Bt = normalize(vec3(b.x, 0., b.y) - U * dot(vec3(b.x, 0., b.y), U));
  q = vec3(sk.x, sk.y, W);
  gl_Position = projectionMatrix * viewMatrix * vec4(p, 1.);
}
