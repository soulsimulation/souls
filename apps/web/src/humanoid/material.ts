// One palette material per composed look. Colour, finish role and roughness come per vertex (the kit's
// _HINFO attribute: [palette slot, finish role, roughness·255, flags]) so a whole part is one draw. The surface
// finish is finish.ts's own shader (skin mottling, weave, hair strands, eye glints...), reused through its
// public hook with the role turned from a uniform into a per-vertex varying. Zero textures; one program for
// every composed body.
import * as THREE from 'three';
import {applyHumanFinish, humanFinishCompile} from '../../../../mars/viewer/app/engine-view/content/details/human-presets/finish.ts';

export const HUMANOID_PROGRAM_KEY = 'eden-humanoid2-v1';
// A finished donor gives humanFinishCompile a role to run with (its role uniform is replaced below).
const donor = new THREE.MeshStandardMaterial({roughness: .5, metalness: 0});
donor.name = 'Skin';
applyHumanFinish('casual', new THREE.SkinnedMesh(new THREE.BufferGeometry(), donor));

const VERTEX_HEAD = /* glsl */`attribute vec4 hinfo;
varying float edenHumanRole;
varying float hSlot;
varying float hRough;
`;
const VERTEX_BODY = /* glsl */`
edenHumanRole=hinfo.y;hSlot=hinfo.x;hRough=hinfo.z/255.;`;
const FRAGMENT_DECL = /* glsl */`varying float edenHumanRole;
varying float hSlot;
varying float hRough;
uniform vec3 hPalette[16];
uniform float hPattern;`;
// Palette colour, then an optional procedural pattern (bind space: glued to the garment): the top's (hPattern mod 16) on the
// cloth of its two slots, the bottom's (hPattern / 16, looks T4) on the bottom slot's cloth and denim. Mirrored on the CPU by
// portrait.ts patternMask; keep the two in step.
const PALETTE = /* glsl */`
{
 int hs=int(hSlot+.5);vec3 hc=hPalette[hs];
 bool hTop=(hs==6||hs==7)&&edenHumanRole>1.5&&edenHumanRole<2.5,hBot=hs==8&&edenHumanRole>1.5&&edenHumanRole<3.5;
 float hk=hTop?mod(hPattern,16.):hBot?floor(hPattern/16.+.01):0.;
 if(hk>.5){
  vec3 ho=hk>8.5&&hk<9.5?hPalette[11]:hPalette[hs==7?6:7],hp=vHumanP;float hm=0.,hf=0.;
  vec2 hq=vec2(hp.x+hp.z*.6,hp.y),hc2=hBot?vec2(.09,.74):vec2(0.,1.25); // 2D garment coordinates; a print's centre
  if(hk<1.5){float q=hp.y*16.;hm=step(.5,fract(q));hf=fwidth(q);} // stripes
  else if(hk<2.5){vec2 q=vec2(hp.y,hp.x+hp.z*.6)*13.;hm=mod(floor(q.x)+floor(q.y),2.);hf=max(fwidth(q.x),fwidth(q.y));} // checks
  else if(hk<3.5){float q=atan(hp.x,hp.z-.04)*26.;hm=smoothstep(.25,.75,abs(fract(q)-.5)*2.)*.55+.2*step(.5,fract(hp.y*40.));hf=fwidth(q);} // knit ribs
  else if(hk<4.5){vec2 q=hq*11.;q.x+=.5*mod(floor(q.y),2.);vec2 c=fract(q)-.5;float r=length(c);hm=step(r,.2+.12*cos(5.*atan(c.y,c.x)))*step(.07,r);hf=fwidth(q.y);} // floral
  else if(hk<5.5){vec2 q=hq*8.;q.x+=.5*mod(floor(q.y),2.);vec2 c=fract(q)-.5;float r=length(c+vec2(.1*c.y,0.));hm=step(r,.27-.35*max(c.y,0.))*step(.09,abs(r-.15))+step(length(c-vec2(.2,.3)),.05);hf=fwidth(q.y);} // paisley
  else if(hk<6.5){vec2 c=hp.xy-hc2;float q=length(c)*30.+atan(c.y,c.x)*2.;hm=.5+.5*sin(q);hf=fwidth(q)*.3;} // tie-dye
  else if(hk<7.5){vec2 q=hq*9.;float n=sin(q.x+sin(q.y*1.7))+sin(q.y*1.3+sin(q.x*1.9+1.));hm=step(.3,n)*.55+step(1.1,n)*.45;hf=fwidth(q.x)*.5;} // camo
  else if(hk<8.5){vec2 q=hq*18.;q.x+=.5*mod(floor(q.y),2.);hm=step(length(fract(q)-.5),.2);hf=fwidth(q.y);} // dots
  else if(hk<9.5){vec2 c=hp.xy-hc2;float r=length(c);hm=step(1.,hp.z*10.)*max(max(step(abs(r-.045),.01),step(r,.016)),step(abs(c.y+.075),.009)*step(abs(c.x),.06));hf=fwidth(r*40.);} // print (front)
  else{vec2 q=hq*12.;q.x+=.5*mod(floor(q.y),2.);vec2 id=floor(q),c=fract(q)-.5+.12*sin(id.yx*3.7+id*1.3);float r=length(c);hm=step(abs(r-.2),.06)*step(.3,fract(atan(c.y,c.x)*.48+id.x*.37));hf=fwidth(q.y);} // animal (leopard rosettes)
  hm=mix(hm,.5,smoothstep(.35,.9,hf));
  hc=mix(hc,ho,hm*.85);
 }
 diffuseColor.rgb=hc;
}
`;

/** Patch a finish.ts-compiled shader into the per-vertex palette variant (exported for the kit test). */
export function humanoidCompile(shader: THREE.WebGLProgramParametersWithUniforms, palette: Float32Array, pattern: {value: number}) {
  humanFinishCompile.call(donor, shader);
  if (!shader.fragmentShader.includes('uniform float edenHumanRole;')) throw Error('finish.ts shader layout changed');
  shader.uniforms.hPalette = {value: palette};
  shader.uniforms.hPattern = pattern;
  shader.vertexShader = VERTEX_HEAD + shader.vertexShader.replace('#include <begin_vertex>', '#include <begin_vertex>' + VERTEX_BODY);
  shader.fragmentShader = shader.fragmentShader.replace('uniform float edenHumanRole;', FRAGMENT_DECL)
    .replace('#include <color_fragment>', '#include <color_fragment>' + PALETTE)
    .replace('#include <roughnessmap_fragment>', '#include <roughnessmap_fragment>\nroughnessFactor=hRough;');
}

export function humanoidMaterial(palette: Float32Array, patternId: number): THREE.MeshStandardMaterial {
  const m = new THREE.MeshStandardMaterial({color: 0xffffff, roughness: .5, metalness: 0, side: THREE.DoubleSide});
  m.name = 'humanoid@2';
  const pattern = {value: patternId};
  m.userData.humanoid = {palette, pattern};
  m.onBeforeCompile = shader => humanoidCompile(shader, palette, pattern);
  m.customProgramCacheKey = () => HUMANOID_PROGRAM_KEY;
  // Material.copy drops the hooks: a copy (a fading body's ghost) would draw white without them
  m.clone = function (this: THREE.MeshStandardMaterial) {
    const c = THREE.MeshStandardMaterial.prototype.clone.call(this) as THREE.MeshStandardMaterial;
    c.onBeforeCompile = this.onBeforeCompile; c.customProgramCacheKey = this.customProgramCacheKey; c.userData.humanoid = this.userData.humanoid; c.clone = this.clone;
    return c;
  };
  return m;
}
