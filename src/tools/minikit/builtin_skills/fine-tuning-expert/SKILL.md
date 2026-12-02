---
name: "fine-tuning-expert"
description: "Model fine-tuning & alignment engineering (Jeffallan/claude-skills fine-tuning-expert): dataset deduplication & contamination guards, LoRA/QLoRA/DPO hyperparameter discipline, held-out evaluation baselines, and quantization checks."
category: "data-ml"
kind: "reference"
globs: ["*lora*.py", "*finetune*.py", "*train*.yaml"]
triggers: ["fine-tuning-expert", "fine-tuning", "finetuning", "lora", "qlora", "peft", "dpo", "sft", "dataset curation", "model training"]
always_apply: false
---

# Fine-Tuning & PEFT Engineering Standards (`Jeffallan/claude-skills`)

## Invariants
1. **Baseline Before Training**: Measure prompt-engineered + RAG performance on a clean held-out eval set first; fine-tune only when consistent style/schema adherence, latency/cost distillation, or domain specialization clearly justifies training.
2. **Data Quality Beats Volume**:
   - Deduplicate near-identical samples (MinHash/exact hash), remove train/eval contamination strictly, and verify chat template / special-token formatting (`<|im_start|>`, BOS/EOS) identically between training and inference.
   - Audit 50+ random samples by eye for truncated answers, conflicting labels, or leaked refusal boilerplate before burning GPU hours.
3. **Disciplined LoRA / QLoRA / DPO Tuning**: Target attention + MLP linear projections (`q_proj`, `k_proj`, `v_proj`, `o_proj`, `gate_proj`, `up_proj`, `down_proj`), use cosine LR decay with warmup, monitor eval loss vs train loss per epoch to catch memorization early, and save deterministic seed/config/dataset manifests.
4. **Post-Training Regression Gate**: Re-run BOTH domain benchmarks AND general capability/safety evals after merging adapters and quantizing (`FP16`/`BF16`/`INT4`) so catastrophic forgetting or quantization degradation never slips into production.
