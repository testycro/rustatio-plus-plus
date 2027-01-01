<script>
  // Link of the workflow view: it takes the color of the action it leads to, and stands out when
  // it is on the path of the selected block.
  import { getContext } from 'svelte';
  import { BaseEdge, getBezierPath } from '@xyflow/svelte';

  let {
    id,
    target,
    sourceX,
    sourceY,
    sourcePosition,
    targetX,
    targetY,
    targetPosition,
    interactionWidth,
  } = $props();
  const workflow = getContext('daemonWorkflow');

  const TRUNK = 42; // from the block to the trunk its far links share
  const BEND = 64; // height of the two curves of such a link

  // A soft curve; towards a block far below, it first goes down next to the source: a direct
  // curve would pass behind the blocks in between
  let path = $derived.by(() => {
    if (targetX - sourceX > TRUNK && targetY - sourceY > 2 * BEND) {
      const x = sourceX + TRUNK;
      const leave = `C${x - 8},${sourceY} ${x},${sourceY + 16} ${x},${sourceY + BEND}`;
      const reach = `C${x},${targetY - 16} ${x + 12},${targetY} ${targetX},${targetY}`;
      return `M${sourceX},${sourceY} ${leave} L${x},${targetY - BEND} ${reach}`;
    }
    return getBezierPath({ sourceX, sourceY, sourcePosition, targetX, targetY, targetPosition })[0];
  });
</script>

<BaseEdge
  {id}
  {path}
  {interactionWidth}
  class={['wf-edge', workflow.edgeTone(target), workflow.onPath(target) && 'wf-edge-path']}
/>
