// Frozen geometry and exact receipt choices, never text similarity or names from generated prose. What is left is the
// journey's shape check and its geometry helpers: the oracle that scored a journey on the old evidence packs
// (journeyOracles) went with #7806.
const options = p => Array.isArray(p.anyOf) ? p.anyOf.map(branch => ({...p, ...branch, anyOf: undefined})) : [p];
// Native held seats are entity#slot. Reject malformed compound identities, never prefix-match entities.
export function seatIdentity(value) {
  const id=typeof value==='string'?value:value?.entityId??value?.entity??value?.id;
  if(typeof id!=='string'||!id||id.split('#').length>2)return null;
  const [entity,embedded]=id.split('#'),slot=embedded??(typeof value==='object'?value?.slot:undefined);
  if(!entity||embedded==='')return null;
  return {entity,slot:typeof slot==='string'&&slot?slot:undefined};
}

// Optional frozen surface polygons constrain a region without depending on human-readable place paths.
export function insidePolygon(pos, polygon) {
  if(!pos?.every(Number.isFinite)||!Array.isArray(polygon)||polygon.length<3)return false;
  let inside=false;
  for(let i=0,j=polygon.length-1;i<polygon.length;j=i++){
    const a=polygon[j],b=polygon[i];if(!Array.isArray(a)||!Array.isArray(b)||a.length!==2||b.length!==2||!a.every(Number.isFinite)||!b.every(Number.isFinite))return false;
    const dx=b[0]-a[0],dz=b[1]-a[1],cross=(pos[0]-a[0])*dz-(pos[1]-a[1])*dx;
    if(Math.abs(cross)<1e-9&&pos[0]>=Math.min(a[0],b[0])&&pos[0]<=Math.max(a[0],b[0])&&pos[1]>=Math.min(a[1],b[1])&&pos[1]<=Math.max(a[1],b[1]))return true;
    if((a[1]>pos[1])!==(b[1]>pos[1])&&pos[0]<(b[0]-a[0])*(pos[1]-a[1])/(b[1]-a[1])+a[0])inside=!inside;
  }
  return inside;
}
export function validateJourney(j) {
  const errors = [];
  if (!j?.fixtureId || !j?.source) errors.push('journey requires fixtureId and immutable source');
  for(const c of j?.firstDestinationChoices??[])if(!c.binding?.ref||(!c.binding?.entityId&&!c.binding?.portable)||!c.binding?.placeId||!c.binding?.entitySha256||c.receipt?.verb!=='walk'||!c.receipt.capabilities?.length)errors.push('first destination requires an exact frozen physical binding and walk capabilities');
  if (!Array.isArray(j?.phases) || !j.phases.length) errors.push('journey.phases required');
  for (const p of j?.phases ?? []) if (p.anyOf && (!Array.isArray(p.anyOf) || !p.anyOf.length)) errors.push('phase anyOf must contain alternatives');
  for (const [i, phase] of (j?.phases ?? []).entries()) for (const p of options(phase)) {
    if (!p.region || !Array.isArray(p.region.pos) || p.region.pos.length !== 2 || !p.region.pos.every(Number.isFinite) || !(p.region.radiusM > 0)) errors.push(`phase ${i} needs frozen region`);
    for(const k of ['includePolygon','excludePolygon'])if(p.region?.[k]&&(!Array.isArray(p.region[k])||p.region[k].length<3||p.region[k].some(v=>!Array.isArray(v)||v.length!==2||!v.every(Number.isFinite))))errors.push(`phase ${i} has invalid ${k}`);
    if (p.receipt?.requiredChosenTargets && (!Array.isArray(p.receipt.requiredChosenTargets) || !p.receipt.requiredChosenTargets.length || p.receipt.requiredChosenTargets.some(x=>typeof x!=='string'||!x))) errors.push(`phase ${i} has invalid required chosen targets`);
    if (p.receipt && !p.receipt.capabilities?.length && !p.receipt.targetIds?.length && !p.receipt.targetRefs?.length) errors.push(`phase ${i} receipt needs exact capabilities/targets`);
  }
  return errors;
}
