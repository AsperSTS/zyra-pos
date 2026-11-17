//! Análisis del negocio (FIX5): las preguntas que el dueño se hace sobre su tienda, contestadas
//! desde el núcleo. Todo es de solo lectura y sale de las ventas, devoluciones, gastos y cierres
//! ya guardados; la interfaz solo lo dibuja.
//!
//! Las fechas se agrupan en hora local. «Hasta cuándo hay datos» es la última venta, no hoy:
//! una historia importada no llega al mes en curso y los meses vacíos de después no cuentan.

mod common;
mod finance;
mod forecast;
mod products;
mod sales;
mod stock;

pub use finance::{finance_analysis, ExpenseSlice, FinanceAnalysis, ShortfallMonth, Waterfall};
pub use forecast::{
    forecast_analysis, BacktestResult, ForecastAnalysis, ForecastMonth, HistoryPoint,
};
pub use products::{
    products_analysis, CategoryProfit, ProductPair, ProductProfit, ProductRepeat, ProductsAnalysis,
};
pub use sales::{
    sales_analysis, DayRank, MonthPoint, PayDays, SalesAnalysis, SalesGoal, WeekdayStat, YearBlock,
};
pub use stock::{stock_analysis, AgeBucket, ParkedProduct, ReorderItem, StockAnalysis};
