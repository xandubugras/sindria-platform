/// All Cala transaction template codes used by this platform.
/// Register these at startup before accepting traffic.
pub mod codes {
    pub const PAYMENT_RECEIVED: &str = "payment_received";
    pub const PAYMENT_SENT: &str = "payment_sent";
    pub const FX_CONVERSION: &str = "fx_conversion";
    pub const FEE_CHARGE: &str = "fee_charge";
    pub const BALANCE_ADJUSTMENT: &str = "balance_adjustment";
}

/// Template parameter schemas (for documentation and validation).
pub struct TemplateParams {
    pub code: &'static str,
    pub description: &'static str,
    pub required_params: &'static [&'static str],
}

pub const ALL_TEMPLATES: &[TemplateParams] = &[
    TemplateParams {
        code: codes::PAYMENT_RECEIVED,
        description: "Credit platform account, debit sender",
        required_params: &[
            "amount_minor",
            "currency",
            "payer_account_id",
            "receiver_account_id",
        ],
    },
    TemplateParams {
        code: codes::PAYMENT_SENT,
        description: "Debit platform account, credit recipient",
        required_params: &[
            "amount_minor",
            "currency",
            "sender_account_id",
            "recipient_account_id",
        ],
    },
    TemplateParams {
        code: codes::FX_CONVERSION,
        description: "FX trade: sell one currency, buy another",
        required_params: &[
            "sell_amount_minor",
            "sell_currency",
            "buy_amount_minor",
            "buy_currency",
        ],
    },
];
