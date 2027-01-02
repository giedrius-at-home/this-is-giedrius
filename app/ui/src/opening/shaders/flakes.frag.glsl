uniform vec3 fc;
uniform float al;
in float a;
void main() {
  float d = length(gl_PointCoord - .5);
  colour = vec4(fc, al * a * smoothstep(.5, .15, d));
}
