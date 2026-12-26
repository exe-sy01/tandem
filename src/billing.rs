//! Direct API usage. Store costs in nano-USD and signed net cache savings.
#[path = "api_rates.rs"]
mod api_rates;
use crate::model::Agent;
// https://platform.claude.com/docs/en/about-claude/pricing
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default)]
pub struct Usage {
    pub saved: i64,
    pub compared: u64,
    pub reported: u64,
    pub input: u64,
    pub read: u64,
    pub write: u64,
    pub output: u64,
    pub nano_usd: u64,
    pub unpriced: u64,
    pub requests: u64,
}

fn rates(model: &str, prompt: u64) -> Option<(u64, u64)> {
    // Only strip a dated snapshot suffix. Never guess the price of a new model.
    let name = model
        .rsplit_once('-')
        .filter(|(_, d)| d.len() == 8 && d.bytes().all(|b| b.is_ascii_digit()))
        .map_or(model, |(m, _)| m);
    Some(match name {
        "claude-fable-5-2" | "claude-mythos-5-2" => (8000, 200),
        "claude-fable-5-1" | "claude-mythos-5-1" => (10000, 250),
        "claude-fable-5" | "claude-mythos-5" => (10000, 1000),
        "claude-opus-5-6" | "claude-opus-5-5" => (4000, 200),
        "claude-opus-5" | "claude-opus-4-8" | "claude-opus-4-7" | "claude-opus-4-6"
        | "claude-opus-4-5" => (5000, 500),
        "claude-opus-4-1" | "claude-opus-4" | "claude-opus-4-0" => (15000, 1500),
        "claude-sonnet-5-6" | "claude-sonnet-5-5" => (2000, 100),
        "claude-sonnet-5" => (2000, 200),
        "claude-sonnet-4-6" | "claude-sonnet-4-5" | "claude-sonnet-4" | "claude-sonnet-4-0" => {
            (3000, 300)
        }
        "claude-haiku-5-5" if prompt > 100_000 => (500, 50),
        "claude-haiku-5-5" => (100, 10),
        "claude-haiku-4-5" => (1000, 100),
        _ => return None,
    })
}

impl Usage {
    pub fn from_response(model: &str, u: &Value) -> Self {
        let n = |key: &str| u[key].as_u64().unwrap_or_default();
        let creation = &u["cache_creation"];
        let hour = creation["ephemeral_1h_input_tokens"]
            .as_u64()
            .unwrap_or_default();
        let short = creation["ephemeral_5m_input_tokens"]
            .as_u64()
            .unwrap_or_default();
        let mut usage = Self {
            input: n("input_tokens"),
            output: n("output_tokens"),
            read: n("cache_read_input_tokens"),
            write: n("cache_creation_input_tokens").max(hour.saturating_add(short)),
            requests: 1,
            ..Self::default()
        };
        if let Some((base, hit)) = rates(model, usage.prompt())
            && u["input_tokens"].is_u64()
            && u["output_tokens"].is_u64()
        {
            // Output is 5x input. Cache writes are 1.25x for 5m and 2x for 1h.
            usage.nano_usd = [
                (usage.input, base),
                (usage.output, base * 5),
                (usage.read, hit),
                (usage.write - hour, base * 5 / 4),
                (hour, base * 2),
            ]
            .into_iter()
            .fold(0u64, |total, (tokens, rate)| {
                total.saturating_add(tokens.saturating_mul(rate))
            });
            let full = (usage.prompt() as i128 + 5 * usage.output as i128) * base as i128;
            usage.saved =
                (full - usage.nano_usd as i128).clamp(i64::MIN as i128, i64::MAX as i128) as i64;
            usage.compared = 1;
        } else {
            usage.unpriced = 1;
        }
        usage
    }

    pub fn from_api(agent: Agent, model: &str, response: &Value) -> Self {
        let u = &response["usage"];
        if agent == Agent::Anthropic {
            return Self::from_response(model, u);
        }
        // Chat Completions includes cached tokens in prompt_tokens.
        let prompt = u["prompt_tokens"]
            .as_u64()
            .or_else(|| u["input_tokens"].as_u64());
        let output = u["completion_tokens"]
            .as_u64()
            .or_else(|| u["output_tokens"].as_u64());
        let read = u["prompt_tokens_details"]["cached_tokens"]
            .as_u64()
            .or_else(|| u["input_tokens_details"]["cached_tokens"].as_u64())
            .or_else(|| u["prompt_cache_hit_tokens"].as_u64())
            .or_else(|| u["cached_tokens"].as_u64())
            .or_else(|| u["cache_read_input_tokens"].as_u64())
            .unwrap_or(0);
        let write = u["prompt_tokens_details"]["cache_write_tokens"]
            .as_u64()
            .or_else(|| u["input_tokens_details"]["cache_write_tokens"].as_u64())
            .unwrap_or(0);
        let total = prompt.unwrap_or_default();
        let mut usage = Self {
            input: total.saturating_sub(read).saturating_sub(write),
            read,
            write,
            output: output.unwrap_or_default(),
            requests: 1,
            ..Self::default()
        };
        // Accept provider-specific units only. Generic cost fields may be in unrelated currencies.
        let charge = match agent {
            Agent::OpenRouter => u["cost"]
                .as_f64()
                .filter(|c| c.is_finite() && *c >= 0.)
                .map(|usd| (usd * 1e9).round() as u64),
            Agent::Xai => u["cost_in_usd_ticks"]
                .as_u64()
                .map(|ticks| ticks.saturating_add(5) / 10),
            _ => None,
        };
        let time = response["created"]
            .as_i64()
            .and_then(|v| chrono::DateTime::from_timestamp(v, 0))
            .unwrap_or_else(chrono::Utc::now);
        let prices = api_rates::standard(agent, model, total, time);
        if let Some((base, hit, out)) = prices
            && prompt.is_some()
            && output.is_some()
            && read.saturating_add(write) <= total
            && matches!(
                response["service_tier"].as_str(),
                None | Some("default" | "standard" | "auto")
            )
            && (write == 0
                || (agent == Agent::OpenAI && model.starts_with("gpt-6"))
                || (agent == Agent::Gemini && model.trim_start_matches("models/").starts_with("gemini-4-")))
        {
            let premium = if agent == Agent::OpenAI
                || (agent == Agent::Gemini
                    && time.date_naive() >= chrono::NaiveDate::from_ymd_opt(2027, 1, 12).unwrap())
            {
                0.25
            } else {
                0.
            };
            let delta = (read as f64 * (base - hit) - write as f64 * base * premium) * 1000.;
            let full = (total as f64 * base + usage.output as f64 * out) * 1000.;
            usage.nano_usd = (full - delta).round() as u64;
            usage.saved = delta.round() as i64;
            usage.compared = 1;
        } else {
            usage.unpriced = 1;
        }
        if let Some(cost) = charge {
            usage.nano_usd = cost;
            usage.reported = 1;
            usage.unpriced = 0;
        }
        usage
    }

    pub fn savings(self) -> String {
        if self.compared == 0 {
            return "Cache savings unavailable".into();
        }
        let amount = self.saved.unsigned_abs() as f64 / 1e9;
        let value = if amount > 0. && amount < 0.0001 {
            "<$0.0001".into()
        } else {
            format!("${amount:.4}")
        };
        let effect = if self.saved < 0 {
            "extra cache cost"
        } else {
            "saved by caching"
        };
        let partial = if self.compared < self.requests {
            " (partial)"
        } else {
            ""
        };
        format!("{value} {effect}{partial}")
    }

    pub fn prompt(self) -> u64 {
        self.input
            .saturating_add(self.write)
            .saturating_add(self.read)
    }

    pub fn add(&mut self, other: Self) {
        self.saved = self.saved.saturating_add(other.saved);
        self.compared += other.compared;
        self.reported += other.reported;
        self.input += other.input;
        self.read += other.read;
        self.write += other.write;
        self.output += other.output;
        self.nano_usd = self.nano_usd.saturating_add(other.nano_usd);
        self.unpriced += other.unpriced;
        self.requests += other.requests;
    }

    pub fn cost(self) -> String {
        if self.requests == self.unpriced {
            return "Cost unavailable".into();
        }
        let suffix = if self.unpriced > 0 { " (partial)" } else { "" };
        let usd = self.nano_usd as f64 / 1e9;
        if usd > 0. && usd < 0.0001 {
            format!("<$0.0001{suffix}")
        } else {
            let estimate = if self.reported == self.requests - self.unpriced {
                ""
            } else {
                "~"
            };
            format!("{estimate}${usd:.4}{suffix}")
        }
    }

    pub fn detail(self) -> String {
        format!(
            "{} {} · {} input tokens · {} read from cache · {} written to cache · {} output tokens",
            self.requests,
            if self.requests == 1 {
                "request"
            } else {
                "requests"
            },
            self.input,
            self.read,
            self.write,
            self.output
        )
    }
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct Credits {
    pub usd: f64,
    pub at_cost: u64,
    pub unknown: u64,
}

impl Credits {
    pub fn remaining(self, usage: Usage) -> Option<f64> {
        if usage.unpriced != self.unknown || usage.nano_usd < self.at_cost {
            return None;
        }
        Some((self.usd - (usage.nano_usd - self.at_cost) as f64 / 1e9).max(0.))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn net_cache_savings_can_be_negative() {
        let mut u = Usage::from_response("claude-sonnet-4-6", &json!({"input_tokens":2,"output_tokens":3,
            "cache_creation_input_tokens":2000,"cache_creation":{"ephemeral_1h_input_tokens":1000}}));
        assert_eq!(u.saved, -3_750_000);
        assert!(u.savings().contains("extra cache cost"));
        u.add(Usage::from_response("claude-sonnet-4-6",&json!({"input_tokens":0,"output_tokens":0,"cache_read_input_tokens":2000})));
        assert_eq!(u.saved,1_650_000);
        assert_eq!(u.compared,2);
    }

    #[test]
    fn provider_charges_override_estimates_and_unknowns_are_explicit() {
        let response=json!({"usage":{"cost":0.002,"cost_in_usd_ticks":37756000,"prompt_tokens":100,"completion_tokens":20}});
        let x=Usage::from_api(Agent::Xai,"grok-4.7",&response);
        assert_eq!((x.nano_usd,x.reported),(3_775_600,1));
        let mut routed=Usage::from_api(Agent::OpenRouter,"vendor/model",&response);
        assert_eq!((routed.nano_usd,routed.reported,routed.compared),(2_000_000,1,0));
        assert!(!routed.cost().starts_with('~'));
        let unknown=Usage::from_api(Agent::OpenAI,"future",&response);
        assert_eq!(unknown.unpriced,1);
        routed.add(unknown);
        assert!(routed.cost().contains("partial"));
        let free=Usage::from_api(Agent::OpenRouter,"free",&json!({"usage":{"cost":0}}));
        assert_eq!((free.unpriced,free.nano_usd),(0,0));
    }

    #[test]
    fn compatible_providers_count_hits_once_and_use_separate_rates() {
        let data=json!({"usage":{"prompt_tokens":1000,"completion_tokens":100,"prompt_tokens_details":{"cached_tokens":400}}});
        for (agent,name,cost,saved) in [
            (Agent::OpenAI,"gpt-5.4-2026-03-05",3_100_000,900_000),
            (Agent::Gemini,"gemini-3.1-flash-lite",310_000,90_000),
            (Agent::Mistral,"mistral-large-4-0",658_000,252_000),
            (Agent::Groq,"openai/gpt-oss-120b",335_000,66_000),
            (Agent::Fireworks,"accounts/fireworks/models/gpt-oss-120b",156_000,54_000),
            (Agent::Together,"moonshotai/Kimi-K3",3_420_000,1_080_000),
        ] {
            let u = Usage::from_api(agent,name,&data);
            assert_eq!((u.prompt(),u.input,u.nano_usd,u.saved),(1000,600,cost,saved),"{name}");
        }
        let write=Usage::from_api(Agent::OpenAI,"gpt-6.3-astra",&json!({"usage":{"prompt_tokens":1000,"completion_tokens":0,
            "prompt_tokens_details":{"cache_write_tokens":1000}}}));
        assert_eq!((write.nano_usd,write.saved),(10_000_000,-2_000_000));
        let deep=Usage::from_api(Agent::DeepSeek,"deepseek-flash",&json!({"created":0,"usage":{
            "prompt_tokens":1000,"prompt_cache_hit_tokens":400,"completion_tokens":100}}));
        assert_eq!((deep.nano_usd,deep.saved),(151_200,58_800));
    }

    #[test]
    fn cache_categories_use_distinct_rates_and_count_once() {
        let u = Usage::from_response(
            "claude-opus-5-5",
            &json!({
                "input_tokens":1000,"cache_creation_input_tokens":3000,
                "cache_creation":{"ephemeral_5m_input_tokens":1000,"ephemeral_1h_input_tokens":2000},
                "cache_read_input_tokens":10000,"output_tokens":100
            }),
        );
        assert_eq!(u.prompt(), 14000);
        assert_eq!(u.nano_usd, 29_000_000);
        assert_eq!(u.cost(), "~$0.0290");
        assert_eq!(rates("claude-haiku-4-5-20251001", 1), Some((1000, 100)));
        assert_eq!(rates("claude-haiku-5-5", 100000), Some((100, 10)));
        assert_eq!(rates("claude-haiku-5-5", 100001), Some((500, 50)));
    }

    #[test]
    fn credit_estimate_only_subtracts_new_spend_and_stops_on_unknown_prices() {
        let mut u = Usage::from_response(
            "claude-opus-4-6",
            &json!({"input_tokens":100000,"output_tokens":0}),
        );
        let balance = Credits {
            usd: 2.,
            at_cost: u.nano_usd,
            unknown: 0,
        };
        assert_eq!(balance.remaining(u), Some(2.));
        u.add(u);
        assert_eq!(balance.remaining(u), Some(1.5));
        u.add(Usage::from_response(
            "claude-opus-future",
            &json!({"input_tokens":100,"output_tokens":40}),
        ));
        assert!(u.cost().contains("partial"));
        assert_eq!(balance.remaining(u), None);
        assert_eq!(
            Usage::from_response("claude-opus-4-6", &Value::Null).cost(),
            "Cost unavailable"
        );
    }
}
