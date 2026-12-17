use anyhow::Result;
use tokio::sync::Mutex as AsyncMutex;

use crate::store::{ensure_rules, write_rules_atomic};
use crate::{DractionRuntime, RuleSummary};

/// Serialises rules.json read-modify-write cycles so two concurrent toggles
/// cannot interleave and drop each other's change. The async mutex is held
/// across the awaits; a sync mutex would block the executor.
static RULES_FILE_LOCK: AsyncMutex<()> = AsyncMutex::const_new(());

impl DractionRuntime {
    pub async fn list_rules(&self) -> Result<Vec<RuleSummary>> {
        Ok(ensure_rules(&self.base_dir)
            .await?
            .into_iter()
            .map(RuleSummary::from)
            .collect())
    }

    /// Flip one rule's `enabled` flag and persist rules.json atomically.
    pub async fn set_rule_enabled(&self, rule_id: &str, enabled: bool) -> Result<()> {
        let _guard = RULES_FILE_LOCK.lock().await;

        let mut rules = ensure_rules(&self.base_dir).await?;
        let rule = rules
            .iter_mut()
            .find(|r| r.id == rule_id)
            .ok_or_else(|| anyhow::anyhow!("Rule not found: {rule_id}"))?;
        rule.enabled = enabled;

        write_rules_atomic(&self.base_dir, &rules).await
    }
}

impl From<draction_domain::rule::Rule> for RuleSummary {
    fn from(rule: draction_domain::rule::Rule) -> Self {
        Self {
            workflow_id: rule.then.workflow_id,
            id: rule.id,
            name: rule.name,
            enabled: rule.enabled,
            order_index: rule.order_index,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rules_lock_serialises_concurrent_toggles() {
        let first = RULES_FILE_LOCK.lock().await;
        let second = tokio::time::timeout(
            std::time::Duration::from_millis(50),
            RULES_FILE_LOCK.lock(),
        )
        .await;
        assert!(second.is_err(), "the second toggle must wait for the first");
        drop(first);

        let third = tokio::time::timeout(
            std::time::Duration::from_millis(500),
            RULES_FILE_LOCK.lock(),
        )
        .await
        .expect("lock must be available once released");
        drop(third);
    }
}
