in vec3 position;
uniform mat4 viewMatrix, projectionMatrix;
in float k;
uniform float tm, px, big, amt;
uniform vec3 eye;
out float a;
void main() {
  vec3 B = vec3(64., 48., 64.), v = vec3(2.6 + k, -4.5 - k * 2.5, 1.2);
  vec3 p = mod(position * B + v * tm +
                   vec3(sin(tm * .8 + k * 40.), 0., cos(tm * .7 + k * 30.)) * .9 - eye,
               B) -
           B * .5 + eye;
  vec4 m = viewMatrix * vec4(p, 1.);
  float D = -m.z;
  a = step(k, amt) * smoothstep(1., 5., D) * (1. - smoothstep(24., 33., D));
  gl_PointSize = px * 3.2 * big * (.5 + k * .5) / max(D, 1.);
  gl_Position = projectionMatrix * m;
}
