import {createWorldWallFrames} from './WorldWallFrames.ts';
import {isFlatBackdrop} from './WorldShoreBankEdges.ts';
import {highestDrawnDecorationSoil} from './WorldDecorationGround.ts';
import {publishedGroundSampler} from './WorldPublishedGround.ts';
import type {SceneInfo} from './WorldGeometry.ts';
import type {AuthoredBoundaryBox} from '../../../mars/viewer/lib/authored-boundaries.ts';
import type {OfficeGuardBox} from '../../../mars/viewer/lib/office-stair-guards.ts';
import {createWorldEdenSurfaceStudy} from './WorldEdenSurfaceStudy.ts';
import {createWorldEdenPlaces} from './WorldEdenPlaces.ts';
import {classroomSlide} from './WorldClassroomLesson.ts';
import {createWorldEdenWind} from './WorldEdenWind.ts';
import {stepSurfaceKit} from './WorldEdenSurfaceKit.ts';
import {collectNightSources,paintNightSources} from './WorldNightLights.ts';
import {paintGroundOcclusion} from './WorldGroundOcclusion.ts';
import {createWorldGroundDetails} from './WorldGroundDetails.ts';
import {EDEN_VIEWER_PLACES} from './WorldEdenPlaceData.ts';
import {applyWorldRealism,applySceneryRealism,releaseWorldRealism,disposeBuildingIdentity,setRealismTime} from './WorldEdenRealism.ts';
import * as THREE from 'three';
import { compileSceneAsync } from './gen-mesh/texture-budget.ts';
import {arrivalMark} from './arrival-marks.ts';
import {createAcademicVenueScenery,academicVenuePlan} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/venue.ts';
import {createEdenNeighborhood} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/neighborhood.ts';
import {createEdenExpansionLandscape} from '../../../mars/viewer/app/engine-view/content/environment/eden-expansion-landscape/landscape.mjs';
import {createEdenPublicQuarter} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/public-quarter.ts';
import {expansionHeight} from '../../../mars/viewer/app/engine-view/content/environment/eden-expansion-landscape/layout.mjs';
import {createEdenGardensYard} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/gardens-yard.ts';
import {buildEdenRegions,FOOTPRINTS} from '../../../mars/viewer/app/engine-view/content/assets/eden-regions/index.ts';
import {createEdenStreetProps} from '../../../mars/viewer/app/engine-view/content/assets/eden-street-props/index.ts';
import {createEdenInteriors} from '../../../mars/viewer/app/engine-view/content/assets/eden-interiors/index.ts';
import {createEdenWayfinding} from '../../../mars/viewer/app/engine-view/content/assets/eden-wayfinding/index.ts';
import {createEdenFacades} from '../../../mars/viewer/app/engine-view/content/assets/eden-facades/index.ts';
import {createEdenEventKit} from '../../../mars/viewer/app/engine-view/content/assets/eden-event-kit/index.ts';
import {createEdenComputers} from '../../../mars/viewer/app/engine-view/content/assets/eden-computers/index.ts';
import {createEdenSportsKit} from '../../../mars/viewer/app/engine-view/content/assets/eden-sports-kit/index.ts';
import {createEdenDistricts} from '../../../mars/viewer/app/engine-view/content/assets/eden-districts/index.ts';
import {createEdenImports} from '../../../mars/viewer/app/engine-view/content/assets/eden-imports/index.ts';
import {createEdenDomeQuarter} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/dome-quarter.ts';
import {createEdenLandmarks} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/eden-landmarks.ts';
import {createEdenVillageFeatures} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/eden-village-features.ts';
import {createEdenStreetDetails} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/eden-street-details.ts';
import {createEdenArtistRow} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/eden-artist-row.ts';
import {createEdenRiverCrossing} from '../../../mars/viewer/app/engine-view/content/assets/eden-expansion-assets/river-crossing.ts';
import {FixtureViews} from '../../../mars/viewer/app/engine-view/fixtures.ts';
import {setHumanGround} from '../../../mars/viewer/app/engine-view/humans.ts';
import {setDepthFitGround} from '../../../mars/viewer/lib/depth-fit.ts';
import {currentClassroomPresentation,type LocalClassroomPresentation} from './WorldClassroomPresentation.ts';
/** One connected visual assembly. New places never manufacture native actors,
 * support, claims or participation. Existing published fixture draws win. */
/** The longest the expansion stays hidden waiting for its programs (P1: was 4 s, under a 4x phone's link time). */
const WARM_CAP_MS=10_000;
/** P1 phones (F12): the landscape needs nothing from the world, so the old Eden page builds it while it still waits for
 * the scene publication; the first expansion takes it. Only before the first expansion (never a spare one after). */
let prebuiltLandscape:ReturnType<typeof createEdenExpansionLandscape>|null=null,expansionMade=false;
export function prebuildEdenLandscape(){if(prebuiltLandscape||expansionMade)return;prebuiltLandscape=createEdenExpansionLandscape(true);}
/** The whole town at once (one task): for tests and tools. The page builds it in slices (createWorldEdenExpansionInSlices). */
export function createWorldEdenExpansion(officeGuards:readonly OfficeGuardBox[]=[],groundPublication?:Pick<SceneInfo,'scene'|'shore'>){
 const steps=buildWorldEdenExpansion(officeGuards,groundPublication);
 for(;;){const step=steps.next();if(step.done)return step.value;}
}
/** #7034: the same town, one part per task. Built whole, it held the main thread for about 2 s on a desktop (4.6 s on a
 * 4x slowed phone); between parts the page draws, reads its stream and answers input. What is drawn, and when it is
 * shown (warm, under the arrival card), do not change. `cancelled()` true between parts drops the parts built so far
 * and resolves null; a part that fails rejects, as the whole build threw. */
export async function createWorldEdenExpansionInSlices(officeGuards:readonly OfficeGuardBox[],groundPublication:Pick<SceneInfo,'scene'|'shore'>|undefined,cancelled:()=>boolean){
 const steps=buildWorldEdenExpansion(officeGuards,groundPublication);
 for(;;){await nextTask();if(cancelled()){steps.return(null as never);return null;}const step=steps.next();if(step.done)return step.value;}
}
/** A new task, behind whatever the page has queued (setTimeout, not scheduler.yield, which would go first). */
const nextTask=()=>new Promise<void>(resolve=>setTimeout(resolve,0));
/** One connected visual assembly, built part by part: each `yield` is a point where the builder may hand the main thread
 * back. Parts are kept until the town is whole; a failed or abandoned build disposes them. */
function* buildWorldEdenExpansion(officeGuards:readonly OfficeGuardBox[],groundPublication:Pick<SceneInfo,'scene'|'shore'>|undefined){
 const group=new THREE.Group(),owners:{group:THREE.Group;dispose():void}[]=[],hidden:THREE.Object3D[]=[];
 group.name='Eden — connected growing world';
 const wallFrames=createWorldWallFrames();owners.push(wallFrames);group.add(wallFrames.group);
 let visualGround:(x:number,z:number)=>number|null=expansionHeight;
 const nativeGround=publishedGroundSampler(groundPublication);let regionalGround:((x:number,z:number)=>number|null)|null=null;
 const proposedGround=(x:number,z:number)=>nativeGround(x,z)??(x>=-30&&x<=30&&z>=-30&&z<=30?0:visualGround(x,z)??regionalGround?.(x,z)??null);
 let authoredBoundaries:AuthoredBoundaryBox[]=[];
 let wind:ReturnType<typeof createWorldEdenWind>|null=null,windWanted=false;
 let surfaceStudy:ReturnType<typeof createWorldEdenSurfaceStudy>|null=null;
 let surfaceGroup:THREE.Group|null=null;
 let extraPlaces:ReturnType<typeof createWorldEdenPlaces>|null=null;
 let lastNative:Record<string,unknown>={};
 let windInput:{group:THREE.Group;plants:any[]}|null=null;
 let venue:ReturnType<typeof createAcademicVenueScenery>,scenery:FixtureViews|undefined,closed=false,built=false;
 const textures=new Set<THREE.Texture>();let generation=0,slideKey='';
 try{
  const landscape=prebuiltLandscape??createEdenExpansionLandscape(true);prebuiltLandscape=null;expansionMade=true;if(!landscape)throw Error('Landscape unavailable');owners.push(landscape);group.add(landscape.group);visualGround=landscape.sampleVisualGround;windInput={group:landscape.group,plants:landscape.planting.plants};surfaceGroup=landscape.group;yield;
  venue=createAcademicVenueScenery(proposedGround);if(!venue)throw Error('Venue unavailable');owners.push(venue);group.add(venue.group);yield;
  const neighborhood=createEdenNeighborhood(proposedGround,{houseOne:'direct-courtyard',houseThree:'lower-roof-route'});if(!neighborhood)throw Error('Neighborhood unavailable');owners.push(neighborhood);group.add(neighborhood.group);yield;
  const publicQuarter=createEdenPublicQuarter(proposedGround,officeGuards);if(!publicQuarter)throw Error('Public quarter unavailable');owners.push(publicQuarter);group.add(publicQuarter.group);yield;
  const gardenYard=createEdenGardensYard(proposedGround);if(!gardenYard)throw Error('Garden yard unavailable');owners.push(gardenYard);group.add(gardenYard.group);yield;
  // Optional scenery: refuses (null) off flat native ground rather than failing the world.
  for(const make of [createEdenDomeQuarter,createEdenLandmarks,createEdenVillageFeatures,createEdenStreetDetails,createEdenArtistRow]){const part=make(proposedGround);if(part){owners.push(part);group.add(part.group);}yield;}
  // Edge lanes (each owns its module): new regions, street props, interiors, commons wayfinding.
  try{const regions=yield* buildEdenRegions(proposedGround);if(regions){owners.push(regions);group.add(regions.group);regionalGround=regions.sampleVisualGround;authoredBoundaries=regions.authoredBoundaries;}}catch(error){console.warn('Eden regional scenery unavailable; unsupported decorative roots are omitted',error);}yield;
  for(const make of [createEdenStreetProps,createEdenInteriors,createEdenWayfinding,createEdenFacades,createEdenEventKit,createEdenComputers,createEdenSportsKit,createEdenDistricts,createEdenImports]){try{const lane=make(proposedGround);if(lane){owners.push(lane);group.add(lane.group);}}catch(error){console.warn('Eden lane scenery unavailable',error);}yield;}
  // Ground details: near-camera grass tufts and wildflowers, worn path edges, field stones, fallen leaves.
  try{const decorationGround=highestDrawnDecorationSoil(groundPublication,visualGround,(x,z)=>regionalGround?.(x,z)??null);const details=createWorldGroundDetails(decorationGround,(x,z)=>{const water=groundPublication?.shore?.metadata.water;if(!water)return false;const b=water.wetBoundsXZ,y=nativeGround(x,z);return x>=b[0]&&x<=b[2]&&z>=b[1]&&z<=b[3]&&y!==null&&y<water.datumY;});owners.push(details);group.add(details.group);}catch(error){console.warn('Eden ground details unavailable',error);}yield;
  const bankY=landscape.sampleVisualGround(-81,-22);if(bankY!==null){const bridge=createEdenRiverCrossing({deckTopY:bankY+.35,bankSample:landscape.sampleVisualGround});if(bridge){owners.push(bridge);group.add(bridge.group);}}
  const buildings=[...neighborhood.plan.map(b=>({id:b.id,group:neighborhood.buildingOwners.find(o=>o.id===b.id)?.group as THREE.Group,root:b.root,parts:b.sourceInspection.parts})),...publicQuarter.plan.map(b=>({id:b.id,group:publicQuarter.group.getObjectByName(b.id) as THREE.Group,root:b.root,parts:b.originalInspection.parts}))];
  if(buildings.some(b=>!b.group))throw Error('Selected building owner unavailable');
  extraPlaces=createWorldEdenPlaces({ground:proposedGround,buildings});owners.push(extraPlaces);group.add(extraPlaces.group);
  scenery=new FixtureViews(true);group.add(scenery.group);yield;
  // Night light pools for every published lamp, lantern, fire and lit window (one repaint of the shared light map).
  try{paintNightSources(collectNightSources(group));}catch(error){console.warn('Eden night light map unavailable',error);}yield;
  // Contact ambient occlusion around every enclosed building and Region house (one paint of the shared map).
  try{paintGroundOcclusion([...EDEN_VIEWER_PLACES.filter(p=>p.enclosed&&p.level===0&&p.kind!=='room'&&p.kind!=='bedroom'&&p.kind!=='kitchen').map(p=>({corners:p.polygon})),...FOOTPRINTS.map(f=>({corners:f.corners}))],proposedGround);}catch(error){console.warn('Eden ground occlusion unavailable',error);}yield;
  built=true;
 }finally{if(!built){scenery?.dispose();for(const owner of owners.reverse())try{owner.dispose();}catch{}}}
 // People's feet and lying bodies rest only on the world's own published ground (#5916): where it has none, the page
 // keeps the world's height for the body and never invents a ground of its own. Depth fitting still uses the scenery's.
 setHumanGround(nativeGround);setDepthFitGround(proposedGround);
 applyWorldRealism(group,{buildings:true});let realismAt=-Infinity;
 /** Shader pre-warm: borrow the renderer from one backdrop draw, then (after that frame) compile the whole
  * scene, the expansion shown, with KHR_parallel_shader_compile via compileAsync. The scenery is shown once its
  * programs are ready (or after WARM_CAP_MS), so no frame blocks on dozens of synchronous compiles. P1 phones: the
  * whole scene, not the expansion alone: the expansion brings a point light, and a light count is part of every lit
  * program, so showing it used to relink every other material in the scene synchronously (live /w/eden on a 4x phone:
  * 57 programs, ~0.75 s of frame stalls ~2 s after the arrival); and the cap was 4 s, under a phone's compile time. */
 let warm=false;const bornAt=performance.now();arrivalMark('expansion-born');
 const prewarm=(base:THREE.Object3D)=>{let host:THREE.Object3D|null=null;base.traverse(o=>{if(!host&&(o as THREE.Mesh).isMesh&&o.visible&&!Object.hasOwn(o,'onBeforeRender'))host=o;});
  if(!host){warm=true;return;}const h:THREE.Object3D=host;
  h.onBeforeRender=function(renderer:THREE.WebGLRenderer,scene:THREE.Scene,camera:THREE.Camera){delete (h as any).onBeforeRender;startWarm(renderer,scene,camera);};};
 // P1: the host draw above never came when the host was out of view (live /w/eden: the 4 s cap showed the town instead,
 // after the card), so the owner also starts it directly (warmUp)
 let warmStarted=false;
 const startWarm=(renderer:THREE.WebGLRenderer,scene:THREE.Object3D,camera:THREE.Camera)=>{if(warmStarted||closed||warm)return;warmStarted=true;setTimeout(()=>{if(closed||warm)return;
   try{const shown=group.visible;group.visible=true;const pending=compileSceneAsync(renderer,scene,camera,30_000);group.visible=shown;pending.then(()=>{warm=true;arrivalMark('expansion-warm');},()=>{warm=true;});}catch{warm=true;}},0);};
 /** Lazily drawn fixtures, commons dressing and native fixtures bring new materials; finish them at most once a second (skinned actors excluded). */
 let backdrop:THREE.Group|null=null;
 const refreshRealism=()=>{const now=performance.now();if(now-realismAt<1000)return;realismAt=now;applyWorldRealism(group,{buildings:true});if(backdrop){applyWorldRealism(backdrop);if(backdrop.parent)applySceneryRealism(backdrop.parent,[group,backdrop]);}};
 const fixtures=academicVenuePlan()!.fixtures;
 const loader=new THREE.TextureLoader(),staticPreviewImage=classroomSlide(0).imageUrl;
 function clearSlide(){generation++;slideKey='';venue!.setProjection(null);for(const texture of textures)texture.dispose();textures.clear();}
 return {group,officeGuards,wallFrames,authoredBoundaries,venue:venue!,sampleVisualGround:(x:number,z:number)=>closed?null:proposedGround(x,z),places:[{id:'commons',label:'Inhabited commons',p:[9,5]},{id:'classroom',label:'Classroom · 20 seats',p:[42,-8]},{id:'homes',label:'Furnished neighborhood',p:[44,23]},{id:'forest',label:'Northern woodland',p:[7,-44]},{id:'gardens',label:'Gardens and cultivated plots',p:[52,50]},{id:'dome-quarter',label:'Dome quarter',p:[99.2,36.5]},{id:'amphitheatre',label:'Amphitheatre and observatory',p:[76,82]},{id:'library',label:'Library, office and market',p:[74,5]},{id:'lake',label:'Lake, river and wetlands',p:[-81,1]}],
  /** Link the scene's programs with the expansion shown (in parallel), then show it; `scene` is the scene it is drawn in. */
  warmUp(renderer:THREE.WebGLRenderer,camera:THREE.Camera,scene:THREE.Scene){startWarm(renderer,scene,camera);},
  replaceCosmeticBackdrop(base:THREE.Group){backdrop=base;realismAt=-Infinity;refreshRealism();prewarm(base);base.traverse(o=>{if(isFlatBackdrop(o)&&o.visible){hidden.push(o);o.visible=false;}});},
  sync(nativeEntities:Record<string,unknown>,history=false,seconds=0){if(closed)return;setRealismTime(seconds);stepSurfaceKit(3);if(!warm&&performance.now()-bornAt>WARM_CAP_MS){warm=true;arrivalMark('expansion-warm-cap');}lastNative=nativeEntities;group.visible=!history&&warm;for(const o of hidden)o.visible=history;if(history){clearSlide();return;}extraPlaces?.sync(nativeEntities,seconds);const missing=fixtures.filter(f=>!Object.hasOwn(nativeEntities,f.id));scenery!.onTick({entities:Object.fromEntries(missing.map(f=>[f.id,f]))} as any);scenery!.render(0,1);refreshRealism();},
  setSurfaceQuality(quality:'Simple'|'Rich'){if(closed)return false;if(!surfaceStudy&&quality==='Simple')return true;if(!surfaceStudy&&surfaceGroup)try{const own=surfaceGroup;releaseWorldRealism(own.children.flatMap(o=>o instanceof THREE.Mesh&&!(o instanceof THREE.InstancedMesh)&&(o.name.startsWith('NEW expansion cosmetic ground')||o.name.startsWith('Connected countryside and forest path')||o.name.startsWith('Cultivated garden plot'))?[o.material as THREE.Material]:[]));surfaceStudy=createWorldEdenSurfaceStudy(own);}catch{return false;}return surfaceStudy?.setQuality(quality)??false;},
  surfaceInspection(){return surfaceStudy?.inspection()??{quality:'Simple',ownTextures:0,ownMaterials:0,extraMeshes:0,extraGeometry:0,HWFrameQualified:false};},
  setWind(enabled:boolean){windWanted=enabled;},
  updateCosmetics(seconds:number,reducedMotion=false){if(closed)return;extraPlaces?.sync(lastNative,seconds);if(windWanted&&!wind&&windInput)try{const plantMaterials=new Set<THREE.Material>();windInput.group.traverse(o=>{if(o instanceof THREE.Mesh)for(const m of ([] as THREE.Material[]).concat(o.material))plantMaterials.add(m);});releaseWorldRealism(plantMaterials);wind=createWorldEdenWind(windInput.group,windInput.plants);}catch{windWanted=false;}wind?.setEnabled(windWanted);wind?.update(seconds,reducedMotion);},
  placeInspection(){return {omitted:extraPlaces?.omitted??[]};},
  windInspection(){return wind?.inspection()??{enabled:false,batches:0,crowns:0,ownedBufferBytes:0,newTextures:0,extraDraws:0,GPUQualified:false};},
  setLocalPresentation(input:LocalClassroomPresentation|undefined,worldId:string,screenPresent:boolean,history=false){
   if(closed)return;const valid=currentClassroomPresentation(input,worldId,screenPresent,history);const staticPreview=!history&&worldId==='pm-preview-eden-20261005'&&!screenPresent;const key=valid?.imageUrl??(staticPreview?staticPreviewImage:null);venue!.group.userData.projectionMode=valid?'local-current-screen':staticPreview?'local-preview-static':'hidden';if(!key){if(slideKey)clearSlide();return;}if(key===slideKey)return;clearSlide();slideKey=key;const expected=++generation;
   const texture=loader.load(key,()=>{if(closed||expected!==generation){if(textures.delete(texture))texture.dispose();return;}texture.colorSpace=THREE.SRGBColorSpace;venue!.setProjection(texture);},undefined,()=>{if(expected===generation)clearSlide();});textures.add(texture);
  },
  dispose(){if(closed)return;closed=true;setHumanGround(null);setDepthFitGround(null);disposeBuildingIdentity();surfaceStudy?.dispose();surfaceStudy=null;wind?.dispose();wind=null;clearSlide();scenery!.dispose();for(const o of hidden)o.visible=true;hidden.length=0;const errors:unknown[]=[];for(const owner of owners.reverse())try{owner.dispose();}catch(e){errors.push(e);}group.removeFromParent();group.clear();if(errors.length)throw new AggregateError(errors,'Eden expansion cleanup');}
 };
}
