cube(`AuditBitemporal`, {
  sql_table: `default.fact_economic_flow_flat`,

  // Audit path — NO pre-aggregations, hits raw ClickHouse
  // Use this for "as-of" queries with specific transaction_time
  measures: {
    totalAmount: {
      sql: `amount_minor`,
      type: `sum`
    }
  },

  dimensions: {
    eventId: { sql: `event_id`, type: `string`, primaryKey: true },
    tenantId: { sql: `tenant_id`, type: `string` },
    currencyCode: { sql: `currency_code`, type: `string` },
    validFrom: { sql: `valid_from`, type: `time` },
    validUntil: { sql: `valid_until`, type: `time` },
    txFrom: { sql: `tx_from`, type: `time` },
    txUntil: { sql: `tx_until`, type: `time` },
    sign: { sql: `_sign`, type: `number` }
  }
  // No preAggregations block — always hits raw table
});
