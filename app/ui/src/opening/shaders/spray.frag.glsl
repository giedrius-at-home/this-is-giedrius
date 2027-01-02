uniform vec3 c;
in float a;
void main() {
  colour = vec4(c, a * .85 * smoothstep(.5, .2, length(gl_PointCoord - .5)));
}
