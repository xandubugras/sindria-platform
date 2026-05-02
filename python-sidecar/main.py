"""
Sindria Platform Python Sidecar
Hosts: Splink (entity resolution) + QuantLib (pricing) + CCXT (exchanges)
One process, one port, three route groups.
"""
from fastapi import FastAPI
from routes import entity_resolution, pricing, exchange

app = FastAPI(
    title="Sindria Python Sidecar",
    description="Entity resolution, financial pricing, and exchange data",
    version="0.1.0"
)

app.include_router(entity_resolution.router, prefix="/resolve", tags=["entity-resolution"])
app.include_router(pricing.router, prefix="/price", tags=["pricing"])
app.include_router(exchange.router, prefix="/exchange", tags=["exchange"])

@app.get("/health")
async def health():
    return {"status": "ok", "services": ["splink", "quantlib", "ccxt"]}
