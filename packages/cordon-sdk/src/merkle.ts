/**
 * The audit log's inclusion proofs (TECH_SPEC.md, 4.1, `/api/audit/:seq/proof`), checked
 * where they are shown: in the browser, without trusting the Guardian that produced them.
 *
 * The tree is SHA-256 over the concatenation of two child hashes, the left one first; a
 * leaf is an entry's `entryHash`; an odd node at the end of a level is carried up unpaired.
 */
import type { AuditProof, MerkleStep } from "./types.ts";
import { fromHex, sha256, toHex } from "./wire.ts";

async function pair(left: Uint8Array, right: Uint8Array): Promise<Uint8Array> {
  const both = new Uint8Array(left.length + right.length);
  both.set(left);
  both.set(right, left.length);
  return sha256(both);
}

/** The root that `proof` leads to from `leafHex`, in hex. */
export async function merkleRootFromProof(
  leafHex: string,
  proof: readonly MerkleStep[],
): Promise<string> {
  let node = fromHex(leafHex);
  for (const step of proof) {
    const sibling = fromHex(step.hash);
    node = step.position === "left" ? await pair(sibling, node) : await pair(node, sibling);
  }
  return toHex(node);
}

/** Whether the proof shows its entry under its root. Whether that root is on chain is a second check. */
export async function verifyAuditProof(proof: AuditProof): Promise<boolean> {
  try {
    const root = await merkleRootFromProof(proof.entry.entryHash, proof.proof);
    return root === proof.merkleRoot.toLowerCase();
  } catch {
    return false;
  }
}

/** The root of `leaves` (hex), and a proof for each: what the Guardian computes. */
export async function merkleTree(
  leaves: readonly string[],
): Promise<{ readonly root: string; readonly proofs: readonly MerkleStep[][] }> {
  if (leaves.length === 0) {
    throw new RangeError("a tree needs a leaf");
  }
  const proofs: MerkleStep[][] = leaves.map(() => []);
  // Each node of a level remembers the leaves under it, so a sibling is added to their proofs.
  let level = leaves.map((leaf, index) => ({ hash: fromHex(leaf), under: [index] }));
  while (level.length > 1) {
    const next: typeof level = [];
    for (let i = 0; i < level.length; i += 2) {
      const [left, right] = [level[i], level[i + 1]];
      if (left === undefined) {
        continue;
      }
      if (right === undefined) {
        next.push(left);
        continue;
      }
      for (const leaf of left.under) {
        proofs[leaf]?.push({ position: "right", hash: toHex(right.hash) });
      }
      for (const leaf of right.under) {
        proofs[leaf]?.push({ position: "left", hash: toHex(left.hash) });
      }
      next.push({
        hash: await pair(left.hash, right.hash),
        under: [...left.under, ...right.under],
      });
    }
    level = next;
  }
  return { root: toHex((level[0] as { hash: Uint8Array }).hash), proofs };
}
