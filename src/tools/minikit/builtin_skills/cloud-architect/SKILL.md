---
name: "cloud-architect"
description: "Multi-cloud architecture standards (Jeffallan/claude-skills cloud-architect): AWS/GCP/Azure Well-Architected pillars, zero-trust network segmentation, OIDC workload identity, DR (RPO/RTO) design, and FinOps cost governance."
category: "infrastructure"
kind: "reference"
globs: ["Pulumi.yaml", "cloudformation*.yaml"]
triggers: ["cloud-architect", "cloud architecture", "well-architected", "multi-cloud", "gcp", "azure", "landing zone", "finops", "rpo", "rto", "vpc design"]
always_apply: false
---

# Multi-Cloud Architecture Standards (`Jeffallan/claude-skills`)

## Invariants
1. **Zero-Trust Identity & Network Segmentation**: Place databases and internal workers in private subnets with explicit ingress/egress rules, authenticate workloads via short-lived OIDC/managed identities (never static IAM access keys), and encrypt data at rest (KMS) and in transit (TLS 1.3).
2. **Explicit Reliability Targets (RPO / RTO)**: Design multi-AZ stateless compute with health-checked load balancing, automated point-in-time DB backups, and documented, periodically tested failover/restore runbooks matching concrete RPO and RTO budgets.
3. **Infrastructure as Code Everywhere**: Provision 100% of production cloud resources through declarative, version-controlled IaC (Terraform/OpenTofu/CDK/Pulumi) with environment parity and drift detection — zero manual click-ops changes in production accounts.
4. **FinOps & Capacity Governance**: Tag every resource (`env`, `service`, `owner`, `cost_center`), right-size compute/storage tiers, set budget anomaly alerts, and enforce lifecycle/retention policies on logs, snapshots, and object buckets.
