<script setup>
// Generate a repeatable ridgeline and tree silhouettes at multiple depths.
let seed = 83
function random() {
  seed = (seed * 16807) % 2147483647
  return seed / 2147483647
}
function ridge(heights, forest = 0) {
  const points = []
  for (let x = 0; x < 1000; x += 2) {
    const n = x / 50, i = Math.floor(n)
    const y = heights[i] + (heights[i+1] - heights[i]) * (n - i) + 2*Math.sin(x/6) + 2*Math.cos(x/13) + random()*3
    points.push(x,y)
    if (forest && x > 420 && random() < .65) {
      const h = (0.2 + random()) * forest
      for (let j = 3; j > 0; j--) points.push(x-h*j*.06, y-h*(1-j*.3), x-h*j*.025, y-h*(1.28-j*.3))
      points.push(x,y-h,x+h*.15,y)
    }
  }
  return 'M0 300L'+points.join(' ')+'L1000 300Z'
}
const layers = [
  ridge([210,195,186,174,154,162,130,119,142,100,120,75,103,136,95,105,88,40,69,45,65]),
  ridge([230,210,200,190,170,149,162,154,117,143,162,136,154,103,122,109,136,97,90,65,83]),
  ridge([260,251,240,230,210,182,176,164,182,156,125,148,175,183,154,164,150,112,139,105,94],6),
  ridge([270,260,242,236,215,228,204,194,207,181,169,189,210,178,185,150,127,137,168,150,128],10),
  ridge([280,277,254,278,252,251,238,209,226,216,208,219,239,227,210,180,174,190,184,148,159],17),
  ridge([300,295,288,275,254,280,266,254,240,246,226,247,264,261,238,218,226,236,213,195,170],30)
]
</script>
<template>
  <svg aria-hidden="true" viewBox="0 0 1000 280" preserveAspectRatio="none">
    <defs>
      <linearGradient id="sky" x2="0" y2="1"><stop stop-color="#98c7ff"/><stop offset=".55" stop-color="#fff1df"/><stop offset="1" stop-color="#97bbfa"/></linearGradient>
      <linearGradient id="fog" x2="0" y2="1"><stop stop-color="#e0f1ff" stop-opacity="0"/><stop offset="1" stop-color="#deedff" stop-opacity=".75"/></linearGradient>
      <radialGradient id="glow"><stop stop-color="#fffad3"/><stop offset="1" stop-color="#ffe5c5" stop-opacity="0"/></radialGradient>
    </defs>
    <path fill="url(#sky)" d="M0 0H1000V280H0Z"/>
    <circle cx="690" cy="93" r="124" fill="url(#glow)"/><circle fill="#fffbe7" cx="690" cy="93" r="39"/>
    <path d="M460 74l142-3 45 3zM720 82l140-3 61 3zM527 91l80-2 76 2z" fill="white" opacity=".65"/>
    <g v-for="(d,i) in layers" :key="i">
      <path :d="d" :fill="['#a5bee0','#799fd1','#547fb6','#355e96','#204674','#122b51'][i]"/>
      <path v-if="i<5" :d="d" fill="url(#fog)" :opacity="1-i*.16"/>
    </g>
    <g stroke="#254675" stroke-width="2" fill="none">
      <path d="M790 132L800 60L810 132M794 100L808 118H792L806 100H794L804 85H796L800 74M789 132L805 118M811 132L795 118"/>
      <path d="M790 52q-9 10 0 20m20-20q9 10 0 20m-27-27q-15 17 0 34m34-34q15 17 0 34" opacity=".65" stroke-linecap="round"/>
      <circle cx="800" cy="62" r="4" fill="#fff"/>
      <path d="M556 51q7-1 11 5q2-6 10-8m11-13q5 0 8 4q3-5 8-6m-67 34q4 0 7 3q2-4 7-5" stroke-width="1.6"/>
    </g>
  </svg>
</template>
<style scoped>
svg{position:absolute;inset:0;width:100%;height:100%;mask-image:linear-gradient(90deg,transparent 7%,#0002 32%,#000 65%)}
html.dark svg{filter:brightness(.67) saturate(1.3) hue-rotate(9deg)}
</style>
